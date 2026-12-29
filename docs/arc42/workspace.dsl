workspace {

    model {

        # People
        admin = person Admin "Configures site, manages extensions, reviews proposals, publishes changes" "Person,Admin"
        author = person Author "Creates and edits content locally on desktop or mobile" "Person,Author"
        visitor = person Visitor "Browses published site content" "Person,Visitor"
        extensionAuthor = person ExtensionAuthor "Writes, builds, and tests plugins with the extension SDK on their own computer" "Person,ExtensionAuthor"

        # Core System
        WhisperCMS = softwareSystem WhisperCMS "Rust-based content engine that hosts untrusted extensions in WebAssembly sandboxes, with Git as the system-of-record" "WhisperCMS,System" {

            # ===== Authoring & Administration =====
            AdminClient = container AdminClient "Planned (features 41 to 56): native, local-first admin and authoring app for macOS, Windows, Linux, Android, iOS, and iPadOS: content editing, configuration, extension management, proposal review, and publishing. The UI reaches the trusted backend only through a mediated bridge." "Rust" "Container,AdminClient" {
                # Clean Architecture circles (constitution Principle I): dependencies point inward
                group "Inbound adapters" {
                    Admin_UI = component Admin_UI "Admin UI (admin console and proposal review; cannot perform privileged operations)" "" "Component,Adapter,Inbound"
                }

                group "Core: domain + application" {
                    Admin_AppServices = component Admin_AppServices "Admin Backend (domain + application crates: author, configure, review change proposals, preview, publish; pure logic behind ports)" "Rust" "Component,Application"
                }

                group "Runtime adapters" {
                    Admin_ExtensionHost = component Admin_ExtensionHost "Extension Host for previews (WebAssembly sandbox; no JIT on iOS/iPadOS; may reload when the administrator changes extensions)" "Rust" "Component,Adapter,Runtime"
                }

                group "Outbound adapters" {
                    Admin_GitAdapter = component Admin_GitAdapter "Git Client (adapter-git: clone/commit/push/pull of environment branches and the review branch)" "Git" "Component,Adapter,Outbound"
                    Admin_IndexAdapter = component Admin_IndexAdapter "Content Index Adapter (adapter-index; local derived index for preview and search)" "Embedded store" "Component,Adapter,Outbound"
                    Admin_FSAdapter = component Admin_FSAdapter "Local Persistence (local instance settings, site configuration, local repo)" "Filesystem" "Component,Adapter,Outbound"
                    Admin_MarketplaceClient = component Admin_MarketplaceClient "Marketplace Client (query extension metadata)" "" "Component,Adapter,Outbound,Optional"
                }

                # Dependencies point inward: adapters implement application ports
                Admin_UI -> Admin_AppServices "Invokes admin commands" "UI-to-backend bridge"
                Admin_AppServices -> Admin_ExtensionHost "Renders previews in the sandbox"
                Admin_AppServices -> Admin_GitAdapter "Commit/push/pull changes; read pending change proposals and commit review decisions"
                Admin_AppServices -> Admin_IndexAdapter "Builds and queries the local content index"
                Admin_AppServices -> Admin_FSAdapter "Read/write local settings & repo state"
                Admin_AppServices -> Admin_MarketplaceClient "Query extension metadata"
            }

            # ===== Publishing & Delivery =====
            Server = container Server "Serves content on macOS, Windows, or Linux, hosts plugins and themes in WebAssembly sandboxes, and runs agent tasks outside the request/response cycle" "Rust" "Container,Server" {
                # Clean Architecture circles (constitution Principle I): dependencies point inward,
                # except from binaries, which are composition roots and may depend on adapters
                group "Binaries (composition roots)" {
                    CLI = component CLI "Command-line interface (setup, maintenance, server control; wires and starts the server)" "Rust" "Component,Binary"
                }

                group "Inbound adapters" {
                    IngressController = component IngressController "Ingress Controller (adapter-http; encryption, rate limits, host, headers, sizes, CORS, methods)" "Rust" "Component,Adapter,Inbound"
                    WebServer = component WebServer "HTTP Router (adapter-http; asks the core what each address answers, sends pages, media, and assets, and reads the messages to endpoints of plugins)" "Rust" "Component,Adapter,Inbound"
                }

                # Core (kernel), trusted
                group "Core: domain + application" {
                    CoreServices = component CoreServices "Domain and Application Services (domain + application crates: content, the pages of the active theme and the built-in ones, revisioning, change-proposal validation and policy decisions)" "Rust" "Component,Application"
                    EventBus = component EventBus "Event Bus (application: implements RequestPhases; takes each request through observe, propose, answer, apply, and finalize, and dispatches events to subscribed handlers in a fixed order within a shared budget)" "Rust" "Component,Application"
                }

                # Stateful runtime services: adapters behind application ports
                group "Runtime adapters" {
                    ExtensionHost = component ExtensionHost "Extension Host (adapter-sandbox: runs each invocation in a sandbox of its own, with only the granted capabilities and within its budget)" "Rust" "Component,Adapter,Runtime"
                    TemplateEngine = component TemplateEngine "Template Engine (adapter-templates: a guard that escapes every output for its place, then minijinja; compiles themes' templates when their packages are checked and renders them within limits)" "Rust" "Component,Adapter,Runtime"
                    AgentRuntime = component AgentRuntime "Agent Runtime (planned, feature 67: adapter crate; schedules and supervises agent tasks outside the request path)" "Rust" "Component,Adapter,Runtime"
                }

                # Extension code, untrusted; runs only inside the sandbox
                group "WebAssembly sandbox (untrusted)" {
                    PluginHandlers = component PluginHandlers "Plugin handlers (observe events, make response proposals, serve plugin endpoints, submit change proposals)" "WebAssembly" "Component,Extension,Untrusted"
                    ThemeHandlers = component ThemeHandlers "Theme handlers (handle page routes and visitor input, declare which response proposals are accepted, answer with a template and its context)" "WebAssembly" "Component,Extension,Untrusted"
                    Agents = component Agents "Agents of agentic extensions (planned, feature 67: run as agent tasks, never on the request path; can only submit change proposals)" "WebAssembly" "Component,Extension,Untrusted"
                }

                group "Outbound adapters" {
                    GitAdapter = component GitAdapter "Content Repository Adapter (adapter-git; content, configuration, and extension packages from Git; commit signer verification; planned, feature 59: review branch)" "Git" "Component,Adapter,Outbound"
                    IndexAdapter = component IndexAdapter "Content Index Adapter (adapter-index; derived, rebuildable from Git)" "Embedded store" "Component,Adapter,Outbound"
                    RenderedCache = component RenderedCache "Rendered Content Cache (adapter-cache; in memory, for as long as a result is valid)" "Rust" "Component,Adapter,Outbound"
                    MarkupAdapter = component MarkupAdapter "Content Markup Adapter (adapter-markup; turns Markdown and permitted HTML into safe HTML; sanitizes last; checks finished feeds)" "Rust" "Component,Adapter,Outbound,Security"
                    ExtDataAdapter = component ExtDataAdapter "Extension Data Adapter (planned, feature 60: per-extension data, isolated per extension; written only through approved change proposals)" "Embedded store" "Component,Adapter,Outbound"
                    OutboundNetwork = component OutboundNetwork "Outbound Network Service (adapter-outbound; capability-gated, host-restricted, time-bounded, circuit-broken calls to the external services that are granted)" "Rust" "Component,Adapter,Outbound,Security"
                    OpsAdapter = component OpsAdapter "Operational Store Adapter (adapter-ops; up to where plugins were told of changed content; planned, feature 57: change proposals, decisions, audit log, visitor personal data, operational settings)" "Embedded store" "Component,Adapter,Outbound"
                    PolicyEngine = component PolicyEngine "Policy Engine (declarative authorization)" "Rust" "Component,Adapter,Outbound,Security"
                    Secrets = component Secrets "Secrets Store (credentials, keys; never exposed to extensions)" "Rust" "Component,Adapter,Outbound,Security"
                    SignatureVerifier = component SignatureVerifier "Signature Verifier (adapter-signing; says which SSH key signed a commit or an extension package)" "Rust" "Component,Adapter,Outbound,Security"
                    ModuleChecker = component ModuleChecker "Module Checker (adapter-wasm; says whether a WebAssembly module is valid and within the limits; runs nothing)" "Rust" "Component,Adapter,Outbound,Security"
                    CertificateAuthorityAdapter = component CertificateAuthorityAdapter "Certificate Authority Adapter (adapter-acme; orders and renews certificates)" "Rust" "Component,Adapter,Outbound,Security"
                    ModelGateway = component ModelGateway "Model Gateway (planned, feature 68: adapter-models; the only route from an agent to a model; never a dependency of request-path crates)" "Rust" "Component,Adapter,Outbound,Security"
                    ToolchainAdapter = component ToolchainAdapter "Toolchain Adapter (adapter-toolchain: compiles an extension project with cargo, or Node.js with AssemblyScript and Binaryen, and writes its package folder; used only by whisper extension build)" "Rust" "Component,Adapter,Outbound"
                }

                # Request path (no model interaction)
                IngressController -> WebServer "Forwards validated HTTP traffic" "HTTP"
                WebServer -> EventBus "Takes each admitted request through its phases (RequestPhases, static dispatch); tells it of the stop"
                EventBus -> ExtensionHost "Runs each subscribed handler with its event and its share of the budget (Sandbox port)"
                ExtensionHost -> ThemeHandlers "Invokes route handlers (bounded); takes their answers"
                ExtensionHost -> PluginHandlers "Invokes event handlers (bounded); collects and checks response proposals"
                ExtensionHost -> CoreServices "Serves capability-gated host interfaces (content queries, change-proposal submission, outbound network)"
                ExtensionHost -> PolicyEngine "Checks capabilities and policies"
                CoreServices -> SignatureVerifier "Verifies the signatures of commits and extension packages"
                CoreServices -> ModuleChecker "Checks the modules of extension packages"
                CoreServices -> TemplateEngine "Compiles a theme's templates when its package is checked, and renders pages (TemplateEngine port)"
                CoreServices -> ExtensionHost "Hands over the modules of checked extension packages at startup, and tries each once; runs the active theme's route handlers; runs a built extension's tests with the server's budgets (harness)"
                WebServer -> CoreServices "Asks what an address is and how it is shown (Answers, static dispatch)"
                CoreServices -> EventBus "Hands over the loaded extensions and their subscriptions; emits system events"
                CoreServices -> IndexAdapter "Updates and queries the content index"
                CoreServices -> RenderedCache "Keeps and reuses rendered content"
                CoreServices -> MarkupAdapter "Checks bodies and renders them as safe HTML; checks feeds that themes and plugins made"
                CoreServices -> OpsAdapter "Records change proposals, decisions, and the audit log; reads visitor personal data for rendering"
                CoreServices -> GitAdapter "Reads content, configuration, and extension packages; verifies commit signers; exchanges pending change proposals on the review branch"
                CoreServices -> PolicyEngine "Authorizes privileged actions and decides change proposals"
                CoreServices -> ExtDataAdapter "Reads extension data; applies approved changes to it"
                CoreServices -> OutboundNetwork "Performs granted outbound calls for extensions"
                CLI -> CoreServices "Invokes setup, maintenance, and extension commands"
                CLI -> IngressController "Starts and stops"
                CLI -> WebServer "Starts and stops"
                CoreServices -> CertificateAuthorityAdapter "Orders a certificate when one is due"
                CoreServices -> IngressController "Puts a certificate in use"
                CoreServices -> Secrets "Keeps the automatic certificate"

                # Extension development (on an author's computer; no site, server, network, or key)
                CoreServices -> ToolchainAdapter "Compiles an extension project and writes its package folder (Toolchain and PackageFolder ports)"

                # Agent tasks (outside the request path)
                EventBus -> AgentRuntime "Delivers agent triggers from outside the request path"
                AgentRuntime -> ExtensionHost "Schedules agent tasks to run in the extension's sandbox"
                ExtensionHost -> Agents "Invokes agents (agent budget)"
                Agents -> ModelGateway "Sends model requests (requires a granted model capability)"
                Agents -> ExtensionHost "Submit change proposals (no other write access)"
                ModelGateway -> PolicyEngine "Checks model capability and policy"
                ModelGateway -> Secrets "Obtains model credentials"
            }

            # ===== Extension development =====
            ExtensionSDK = container ExtensionSDK "Extension SDK: guest libraries compiled into plugin and theme modules (whispercms for Rust, @whispercms/sdk for AssemblyScript) and whispercms-test for authors' Rust tests; never linked into WhisperCMS" "Rust, AssemblyScript" "Container,SDK"

            # Internal data stores (modeled as containers); engines are chosen per store in feature plans
            ContentIndex = container ContentIndex "Derived store: structured content, metadata, and search indexes; rebuildable from Git, never backed up" "Embedded store" "Container,Database,Derived"
            OpsStore = container OpsStore "Planned (feature 57): authoritative store of the site, held by servers: change proposals, decisions, audit log, visitor personal data, operational settings; backed up" "Embedded store" "Container,Database,Authoritative"

            ExtensionData = container ExtensionData "Planned (feature 60): authoritative store: per-extension data that is not content (counters, subscriber lists, form entries); backed up" "Embedded store" "Container,Database,Authoritative"

            # Container-to-container wiring
            Server -> ContentIndex "Updates and queries content and search indexes"
            Server -> OpsStore "Records change proposals, decisions, and the audit log"
            Server -> ExtensionData "Reads and updates per-extension data"
            AdminClient -> ContentIndex "Builds a local content index for preview and search"
        }

        # External Systems
        GitRepo = softwareSystem GitRepo "System-of-record for content, configuration, and extensions" "External,System,Git" {
            # Internal data store (modeled as a container)
        }
        VisitorDesktop = softwareSystem VisitorDesktop "The browsers that visitors use from their desktops" "Browser,Windows,MacOS,iOS,Android"

        
        Marketplace = softwareSystem Marketplace "Index of publicly available extensions (optional; planned, feature 79)" "External,System,Marketplace,Optional"
        ExternalServices = softwareSystem ExternalServices "Services that extensions are granted to call: media, email, spam checks, embed providers (optional)" "External,System,Optional"
        CertificateAuthority = softwareSystem CertificateAuthority "Gives certificates for the site's host names, by default Let's Encrypt (optional)" "External,System,Optional"
        ModelEndpoint = softwareSystem ModelEndpoint "AI model used by the agents of agentic extensions (optional; planned, feature 68)" "External,System,Model,Optional"
        Compilers = softwareSystem Compilers "The author's compilers: cargo for wasm32-unknown-unknown, or Node.js with AssemblyScript and Binaryen" "External,System"

        # People ↔ Systems
        admin -> AdminClient "Configures site, manages extensions, reviews proposals" "Local UI"
        admin -> CLI "Sets up and maintains server instances" "Command line"
        author -> AdminClient "Creates and edits content" "Local UI"
        visitor -> IngressController "Requests pages and assets" "HTTPS"
        visitor -> ExternalServices "Loads media from, on the hosts that the policy grants" "HTTPS" "Optional"
        extensionAuthor -> ExtensionSDK "Writes plugin handlers with" "Rust or AssemblyScript"
        extensionAuthor -> CLI "Starts, builds, and tests plugins" "whisper extension new, build, test"
        ExtensionSDK -> CLI "Runs whisper extension build and test for Rust tests (whispercms-test)" "Process"
        PluginHandlers -> ExtensionSDK "Are written with the SDK's typed events and commands, compiled into the module"

        # Systems ↔ External Systems
        AdminClient -> GitRepo "Commit & push environment branches; review change proposals on the review branch" "Git"
        Server -> GitRepo "Pulls and verifies commits at its start; planned: while it runs (features 39 and 40), and pushes pending change proposals to the review branch (59)" "Git"
        AdminClient -> Marketplace "Search extension metadata" "" "Optional"
        OutboundNetwork -> ExternalServices "Calls granted hosts for extensions" "HTTPS" "Optional"
        CertificateAuthorityAdapter -> CertificateAuthority "Orders certificates" "HTTPS (ACME)" "Optional"
        CertificateAuthority -> IngressController "Checks proofs" "HTTPS/HTTP" "Optional"
        ModelGateway -> ModelEndpoint "Sends model requests for agent tasks; never from the request path" "" "Optional"
        ToolchainAdapter -> Compilers "Runs in the plugin's project" "Process"

        deploymentEnvironment Server {

            GitServer = deploymentNode "Git Remote" "Hosted or self-hosted Git service" {
                softwareSystemInstance GitRepo
            }

            Edge = deploymentNode "Public Internet" "Network" {
                softwareSystemInstance VisitorDesktop
            }

            AuthorityHost = deploymentNode "Certificate Authority" "Optional; by default Let's Encrypt" {
                softwareSystemInstance CertificateAuthority
            }

            ModelHost = deploymentNode "Model Endpoint" "Optional; same machine or remote service" {
                softwareSystemInstance ModelEndpoint
            }

            ProdServer = deploymentNode "WhisperCMS Server Node" "Bare metal, VM, or container on macOS, Windows, or Linux" {
                deploymentNode "Content Delivery Server" "Standalone binary containing the core and the server adapters; configuration changes make a second instance in the process, which takes the place of the first (blue-green)" "Rust binary" {
                    containerInstance Server
                }
                deploymentNode "Local Storage" "Git clone, content index, and operational store" "Filesystem" {
                    containerInstance ContentIndex
                    containerInstance OpsStore
                    containerInstance ExtensionData
                }
            }

            # Runtime relationships
            ProdServer -> GitServer "Pull; push the review branch" "Git"
            Edge -> ProdServer "Traffic from visitors on configurable ports" "HTTPS"
        }

        deploymentEnvironment Admin {

            # Admin clients run on desktop and mobile platforms
            AdminMachine = deploymentNode "Admin Workstation" "macOS/Windows/Linux" {
                containerInstance AdminClient
                deploymentNode "Local Storage" "Git clone and local content index" "Filesystem" {
                    containerInstance ContentIndex
                }
            }

            AdminMobile = deploymentNode "Admin Mobile Device" "Android/iOS/iPadOS" {
                containerInstance AdminClient
                deploymentNode "App Storage" "Git clone and local content index" "App sandbox" {
                    containerInstance ContentIndex
                }
            }

            GitRemote = deploymentNode "Git Remote" "Hosted or self-hosted Git service" {
                softwareSystemInstance GitRepo
            }

            MarketplaceHost = deploymentNode "Extension Marketplace" "Optional" {
                softwareSystemInstance Marketplace
            }

            # Runtime relationships
            AdminMachine -> GitRemote "Push/Pull" "Git"
            AdminMobile -> GitRemote "Push/Pull" "Git"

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

        # Component views (Clean Architecture with hexagonal ports)
        # The server's components are shown in four small views drawn from the same model:
        # the request path (arc42 6.3), the agent path (arc42 6.6), CLI operations (arc42 5.8),
        # and extension development (arc42 5.9 and 6.9).
        component Server WhisperCMS-Component-Server-RequestPath {
            include visitor
            include IngressController WebServer
            include EventBus ExtensionHost TemplateEngine CoreServices
            include ThemeHandlers PluginHandlers
            include IndexAdapter MarkupAdapter RenderedCache OpsAdapter GitAdapter PolicyEngine ExtDataAdapter
            exclude "CoreServices -> IngressController"
            exclude "CoreServices -> ExtensionHost"
            autolayout lr
            title "WhisperCMS - Server - Request Path (no model interaction)"
        }

        component Server WhisperCMS-Component-Server-AgentPath {
            include EventBus AgentRuntime ExtensionHost Agents
            include CoreServices OpsAdapter
            include ModelGateway PolicyEngine Secrets ModelEndpoint OutboundNetwork ExternalServices
            exclude "EventBus -> ExtensionHost"
            exclude "CoreServices -> EventBus"
            exclude "CoreServices -> ExtensionHost"
            autolayout lr
            title "WhisperCMS - Server - Agent Path (outside the request path)"
        }

        component Server WhisperCMS-Component-Server-Operations {
            include admin CLI CoreServices
            include IngressController WebServer
            include GitAdapter IndexAdapter MarkupAdapter OpsAdapter PolicyEngine
            include SignatureVerifier ModuleChecker
            include Secrets CertificateAuthorityAdapter CertificateAuthority
            exclude "IngressController -> WebServer"
            autolayout lr
            title "WhisperCMS - Server - Operations (CLI setup and maintenance)"
        }

        component Server WhisperCMS-Component-Server-ExtensionDevelopment {
            include extensionAuthor ExtensionSDK CLI CoreServices
            include ToolchainAdapter Compilers ModuleChecker ExtensionHost PluginHandlers
            exclude "ExtensionHost -> CoreServices"
            autolayout lr
            title "WhisperCMS - Server - Extension Development (building and testing a plugin)"
        }

        component AdminClient WhisperCMS-Component-AdminClient {
            include *
            autolayout lr
            title "WhisperCMS - Admin Client - Component Diagram"
        }
        deployment WhisperCMS Server WhisperCMS-Deployment-Server {
            include *
            autolayout lr
            title "WhisperCMS - Deployment - Server"
        }

        deployment WhisperCMS Admin WhisperCMS-Deployment-AdminClient {
            include *
            autolayout lr
            title "WhisperCMS - Deployment - Admin Client"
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
