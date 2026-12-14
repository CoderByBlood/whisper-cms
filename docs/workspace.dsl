workspace {

    model {

        # People
        admin = person Admin "Configures site, manages extensions, publishes changes" "Person,Admin"
        author = person Author "Creates and edits content locally" "Person,Author"
        visitor = person Visitor "Browses published site content" "Person,Visitor"

        # Core System
        WhisperCMS = softwareSystem WhisperCMS "Rust-based content engine that hosts untrusted extensions in WebAssembly sandboxes, with Git as the system-of-record" "WhisperCMS,System" {

            # ===== Authoring & Administration =====
            DesktopAdmin = container DesktopAdmin "Local-first admin app for configuration, extension management, and publishing. The UI reaches the trusted backend only through a mediated bridge." "Rust" "Container,Desktop" {
                Desktop_UI = component Desktop_UI "Admin UI (admin console; cannot perform privileged operations)" "" "Component,Adapter,Inbound"
                Desktop_AppServices = component Desktop_AppServices "Admin Backend (trusted application services: configure, preview, publish; owns filesystem and Git access)" "Rust" "Component,Application"
                Desktop_GitAdapter = component Desktop_GitAdapter "Git Client (clone/commit/push/pull; staging/preview/main)" "Git" "Component,Adapter,Outbound"
                Desktop_FSAdapter = component Desktop_FSAdapter "Local Persistence (local instance settings, site configuration, local repo)" "Filesystem" "Component,Adapter,Outbound"
                Desktop_MarketplaceClient = component Desktop_MarketplaceClient "Marketplace Client (query extension metadata)" "" "Component,Adapter,Outbound,Optional"

                # Hexagonal dependencies (inward)
                Desktop_UI -> Desktop_AppServices "Invokes admin commands" "UI-to-backend bridge"
                Desktop_AppServices -> Desktop_GitAdapter "Commit/push/pull changes"
                Desktop_AppServices -> Desktop_FSAdapter "Read/write local settings & repo state"
                Desktop_AppServices -> Desktop_MarketplaceClient "Query extension metadata"
            }

            # ===== Publishing & Delivery =====
            Server = container Server "Serves content, hosts plugins and themes in WebAssembly sandboxes, and runs agent tasks outside the request/response cycle" "Rust" "Container,Server" {
                # Inbound adapters
                CLI = component CLI "Command-line interface (setup, maintenance, server control)" "Rust" "Component,Adapter,Inbound"
                IngressController = component IngressController "Ingress Controller (CORS, methods, headers, rate limits)" "Rust" "Component,Adapter,Inbound"
                WebServer = component WebServer "HTTP Router (maps routes to active Theme handlers)" "Rust" "Component,Adapter,Inbound"

                # Core (kernel), trusted
                CoreServices = component CoreServices "Domain and Application Services (content, revisioning, validation of commands)" "Rust" "Component,Application"
                EventBus = component EventBus "Event Bus (typed request/content/response/system events and commands)" "Rust" "Component,Application"
                ExtensionHost = component ExtensionHost "Extension Host (manifest validation, sandbox lifecycle, capability enforcement, execution budgets)" "Rust" "Component,Application"
                TemplateEngine = component TemplateEngine "Template Engine (host service; renders precompiled theme templates)" "Rust" "Component,Application"
                AgentRuntime = component AgentRuntime "Agent Runtime (schedules and supervises agent tasks outside the request path)" "Rust" "Component,Application"

                # Extension code, untrusted; runs only inside the sandbox
                group "WebAssembly sandbox (untrusted)" {
                    PluginHandlers = component PluginHandlers "Plugin handlers (observe events, return proposals)" "WebAssembly" "Component,Extension,Untrusted"
                    ThemeHandlers = component ThemeHandlers "Theme handlers (handle routes, apply proposals, write responses)" "WebAssembly" "Component,Extension,Untrusted"
                    Agents = component Agents "Agents of agentic extensions (run as agent tasks, never on the request path)" "WebAssembly" "Component,Extension,Untrusted"
                }

                # Outbound adapters
                GitAdapter = component GitAdapter "Content Repository Adapter (content, configuration, and extension packages from Git)" "Git" "Component,Adapter,Outbound"
                SQLiteAdapter = component SQLiteAdapter "Persistence Adapter (runtime cache & indexing)" "SQLite/LibSQL" "Component,Adapter,Outbound"
                PolicyEngine = component PolicyEngine "Policy Engine (declarative authorization)" "Rust" "Component,Adapter,Outbound,Security"
                Secrets = component Secrets "Secrets Store (credentials, keys; never exposed to extensions)" "Rust" "Component,Adapter,Outbound,Security"
                ModelGateway = component ModelGateway "Model Gateway (the only route to a model; not available on the request path)" "Rust" "Component,Adapter,Outbound,Security"

                # Request path (no model interaction)
                IngressController -> WebServer "Forwards validated HTTP traffic" "HTTP"
                WebServer -> EventBus "Matches the theme route and emits request events"
                EventBus -> ExtensionHost "Dispatches events to subscribed handlers"
                ExtensionHost -> ThemeHandlers "Invokes route handlers (bounded); takes render and write commands"
                ExtensionHost -> PluginHandlers "Invokes event handlers (bounded); collects proposals"
                ExtensionHost -> TemplateEngine "Renders templates with the theme's context"
                ExtensionHost -> CoreServices "Serves capability-gated host interfaces (content queries, typed commands)"
                ExtensionHost -> PolicyEngine "Checks capabilities and policies"
                ExtensionHost -> GitAdapter "Loads extension packages at startup"
                CoreServices -> EventBus "Emits content and system events"
                CoreServices -> SQLiteAdapter "Populates and queries the runtime cache"
                CoreServices -> GitAdapter "Reads content and configuration"
                CoreServices -> PolicyEngine "Authorizes sensitive actions"
                CLI -> CoreServices "Invokes setup and maintenance commands"

                # Agent tasks (outside the request path)
                EventBus -> AgentRuntime "Delivers agent triggers from outside the request path"
                AgentRuntime -> ExtensionHost "Schedules agent tasks to run in the extension's sandbox"
                ExtensionHost -> Agents "Invokes agents (agent budget)"
                Agents -> ModelGateway "Sends model requests (requires a granted model capability)"
                ModelGateway -> PolicyEngine "Checks model capability and policy"
                ModelGateway -> Secrets "Obtains model credentials"
            }

            # Internal data store (modeled as a container)
            ContentDB = container ContentDB "Runtime cache for structured content, metadata, and indexes; rebuilt from Git" "SQLite/LibSQL" "Container,Database"


            # Container-to-container wiring
            Server -> ContentDB "Reads/Writes cached content & indexes" "SQL"
        }

        # External Systems
        GitRepo = softwareSystem GitRepo "System-of-record for content, configuration, and extensions" "External,System,Git" {
            # Internal data store (modeled as a container)
        }
        VisitorDesktop = softwareSystem VisitorDesktop "The browsers that visitors use from their desktops" "Browser,Windows,MacOS,iOS,Android"

        
        Marketplace = softwareSystem Marketplace "Index of publicly available extensions (optional)" "External,System,Marketplace,Optional"
        ModelEndpoint = softwareSystem ModelEndpoint "AI model used by the agents of agentic extensions (optional)" "External,System,Model,Optional"

        # People ↔ Systems
        admin -> DesktopAdmin "Configures site, manages extensions" "Local UI"
        admin -> CLI "Sets up and maintains server instances" "Command line"
        author -> DesktopAdmin "Creates and edits content" "Local UI"
        visitor -> Server "Requests pages and assets" "HTTP/HTTPS"

        # Systems ↔ External Systems
        DesktopAdmin -> GitRepo "Commit & push staging/preview/main branches" "Git"
        Server -> GitRepo "Clone/Pull latest commits on startup/interval" "Git"
        DesktopAdmin -> Marketplace "Search extension metadata" "" "Optional"
        ModelGateway -> ModelEndpoint "Sends model requests for agent tasks; never from the request path" "" "Optional"

        deploymentEnvironment Server {

            GitServer = deploymentNode "Git Remote" "Hosted or self-hosted Git service" {
                softwareSystemInstance GitRepo
            }

            Edge = deploymentNode "Public Internet" "Network" {
                softwareSystemInstance VisitorDesktop
            }

            ModelHost = deploymentNode "Model Endpoint" "Optional; same machine or remote service" {
                softwareSystemInstance ModelEndpoint
            }

            ProdServer = deploymentNode "WhisperCMS Server Node" "Bare metal, VM, or container" {
                deploymentNode "Content Delivery Server" "Standalone binary containing the core and the server adapters" "Rust binary" {
                    containerInstance Server
                }
                deploymentNode "Local Storage" "Git clone and runtime cache" "Filesystem" {
                    containerInstance ContentDB
                }
            }

            # Runtime relationships
            ProdServer -> GitServer "Pull" "Git"
            Edge -> ProdServer "Traffic from visitors on configurable ports" "HTTP/HTTPS"
        }

        deploymentEnvironment Desktop {

            # Top-level runtime environment
            AdminMachine = deploymentNode "Admin Workstation" "Windows/macOS/Linux" {
                # Could host AdminTheme SPA locally if desired
                containerInstance DesktopAdmin
            }

            GitRemote = deploymentNode "Git Remote" "Hosted or self-hosted Git service" {
                softwareSystemInstance GitRepo
            }

            MarketplaceHost = deploymentNode "Extension Marketplace" "Optional" {
                softwareSystemInstance Marketplace
            }

            # Runtime relationships
            AdminMachine -> GitRemote "Push/Pull" "Git"

        }
    }

    views {

        # System Landscape (high-level)
        systemContext WhisperCMS WhisperCMS-Context {
            include *
            autolayout lr
            title "WhisperCMS - System Context"
        }

        # Container view
        container WhisperCMS WhisperCMS-Containers {
            include *
            autolayout lr
            title "WhisperCMS - Container Diagram"
        }

        # Component views (Hexagonal)
        component Server WhisperCMS-Component-Server {
            include *
            autolayout lr
            title "WhisperCMS - Server - Component Diagram"
        }

        component DesktopAdmin WhisperCMS-Component-DesktopAdmin {
            include *
            autolayout lr
            title "WhisperCMS - DesktopAdmin - Component Diagram"
        }
        deployment WhisperCMS Server WhisperCMS-Deployment-Server {
            include *
            autolayout lr
            title "WhisperCMS - Deployment - Server"
        }

        deployment WhisperCMS Desktop WhisperCMS-Deployment-Desktop {
            include *
            autolayout lr
            title "WhisperCMS - Deployment - Desktop"
        }

        # Styles (template style)
        styles {
            element "Person" {
                background #08427b
                color #ffffff
                shape Person
            }
            element "Software System" {
                background #1168bd
                color #ffffff
            }
            element "Container" {
                background #438dd5
                color #ffffff
            }
            element "Component" {
                background #85bbf0
                color #000000
            }
            element "application" {
                shape Diamond
            }
            element "interface" {
                background "#6DB33F"
                color "#ffffff"
                shape Circle
            }
            element "api" {
                background "#6DB33F"
                color "#ffffff"
                shape Component
            }
            element "service" {
                background #facc2e
                color #000000
                shape Hexagon
            }
            element "ui" {
                shape WebBrowser
            }
            element "library" {
                background #e67e22
                color #ffffff
                shape Folder
            }
            element "external" {
                background "#999999"
                color "#ffffff"
            }
            element "router" {
                shape Pipe
            }
            element "Database" {
                shape Cylinder
            }
        }
    }
}
