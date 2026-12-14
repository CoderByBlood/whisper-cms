# 07 Deployment View
## 7.1 Overview
**Summary:** WhisperCMS uses a hybrid deployment architecture combining local-first administration, Git-based synchronization, and isolated server runtimes.

The system consists of two primary deployable artifacts:

1. **WhisperCMS Server** – hosts content delivery, extension execution, and public site rendering.
2. **WhisperCMS Desktop Admin** – provides a local, offline-capable administration environment.

These two components communicate only through **Git repositories**, not through direct API calls.
Git serves as the **synchronization and audit boundary**, ensuring all configuration and content are versioned and verified.

Extensions are not deployed as separate processes or services. They are WebAssembly modules that arrive with the Git repository and run inside the sandboxes of the runtime that hosts them.

A **model endpoint** is an optional external dependency. It is used only by agent tasks and never by the request/response cycle.

Deployment is described by role. Technology selections are recorded in sections 04 and 09.

## 7.2 Deployment Context
**Summary:** The deployment context defines how WhisperCMS interacts with users, external services, and infrastructure boundaries.

**Key Concept:**
Git acts as the **delivery and control channel** between admin and server, replacing traditional REST or RPC interfaces.

### External Dependencies
| Dependency | Required | Used By | Purpose |
| ---------- | -------- | ------- | ------- |
| **Git remote** | For synchronization between machines. | Server, Desktop Admin | Carries content, configuration, and extensions. |
| **Extension marketplace** | No. | Desktop Admin | Extension discovery. |
| **Model endpoint** | No. | Agent tasks | Model interaction for agentic extensions. |

## 7.3 WhisperCMS Server Deployment
**Summary:** The server is a standalone Rust binary that runs the ingress controller, the web server, and the core with its extension host, connected to Git and SQLite.

![WhisperCMS Server Deployment](../diagrams/structurizr-WhisperCMS-Deployment-Server.svg)
![WhisperCMS Server Deployment Key](../diagrams/structurizr-WhisperCMS-Deployment-Server-key.svg)

### **Runtime Components**
| Component | Description |
| --------- | ----------- |
| **Binary** | Compiled Rust executable containing the core and the server adapters. |
| **Ingress Controller** | Edge layer for request validation and forwarding. |
| **Web Server** | Hosts routes mapped to active Theme handlers. |
| **SQLite / LibSQL** | File-based local data store for indexing and fast queries. |
| **Local Storage** | For the Git clone, content, templates, and media. |
| **Extension Sandboxes** | WebAssembly sandboxes, hosted by the server process, that run plugin and theme modules. |
| **Agent Runtime and Model Gateway** | Host agent tasks and mediate model access; idle when no agentic extension is installed. |
| **Policy Engine** | Enforces runtime authorization rules. |
| **Secrets Store** | Manages credentials and keys securely. |

### **Deployment Environment**
- **Host:** bare metal, virtual machine, or container.
- **Networking:**
  - Inbound HTTP/HTTPS on configurable ports.
  - Outbound access to remote Git repositories.
  - Outbound access to a model endpoint, only where agent tasks with a granted model capability run.
- **Persistence:**
  - Git repository cloned to local storage.
  - SQLite database on local storage. It is a cache and can be rebuilt from the Git repository.
- **Configuration:** local instance settings identify the repository and the site directory.

### Lifecycle
1. Clone or update Git repository on start.
2. Populate SQLite from repository content.
3. Validate, load, and sandbox plugins/themes.
4. Start the ingress controller and web server.
5. Serve requests and dispatch events.
6. Periodically pull Git updates for content sync.

## 7.4 WhisperCMS Desktop Deployment
**Summary:** The desktop admin is a cross-platform application whose user interface is separated from a trusted Rust backend.

![WhisperCMS Desktop Deployment](../diagrams/structurizr-WhisperCMS-Deployment-Desktop.svg)
![WhisperCMS Desktop Deployment Key](../diagrams/structurizr-WhisperCMS-Deployment-Desktop-key.svg)

The diagram shows no model endpoint for the desktop. Whether the desktop runtime runs agent tasks is an open point (see 7.8).

### Deployment Characteristics
| Aspect | Description |
| ------ | ----------- |
| **Platform** | Windows, macOS, Linux. |
| **Distribution** | Installable application for each platform. |
| **Backend** | Rust backend containing the core; executes all privileged operations. |
| **Frontend** | Admin UI that reaches the backend only through the UI-to-backend bridge. |
| **Storage** | Local Git repositories on the user's machine. |
| **Connectivity** | Outbound access to remote Git repositories and, if enabled, the marketplace; no open network ports. |
| **Security Model** | The UI is isolated from file I/O; all privileged actions are routed through the backend. |

### Deployment Flow
1. User installs WhisperCMS Desktop from a release bundle.
2. On first run, the app asks for:
	- Repository location (local or remote).
	- Credentials for the remote repository.
	- Desired site directory.
3. The backend initializes the Git repo and writes the local instance settings.
4. User interface launches, rendering the admin console.
5. User performs local actions (enable plugins, configure themes, edit content).
6. Commits pushed to remote Git repository — propagating changes to the server.

**Result:**
Desktop Admin operates fully offline, only requiring Git access for synchronization.

## 7.5 Git Repository Deployment
**Summary:** Git repositories form the integration and distribution boundary for configuration, content, and extensions.

### Repository Roles
| Repository | Purpose |
| ---------- | ------- |
| **Content Repository** | Stores site data, configurations, and user-generated content. |
| **Extension Repository** | Contains extension packages: manifests, WebAssembly modules, and theme templates and assets. |
| **Remote System-of-Record** | Centralized Git origin used for production deployment. |

Because Git is the only channel between admin and server, an extension module reaches a server through Git. The modules a server runs are therefore determined by the commit it has checked out.

### Example Branch Structure
| Branch | Purpose |
| ------ | ------- |
| **main** | Live production state. |
| **staging** | Pre-production review before promotion to main. |
| **preview** | Temporary branch for draft changes. |

Each branch is auditable; merges correspond to promotion events (e.g., staging → production).

## 7.6 Deployment Scenarios
**Summary:** WhisperCMS supports three typical deployment topologies.

### Scenario A: Local-Only (Offline Mode)
- Desktop Admin and Server both run on the same machine.
- Useful for single-user or development setups.
- Git repository is local; no network access required.
- Agent tasks that need a model can complete offline only if the model endpoint is on the same machine.

### Scenario B: Distributed Site
- Desktop Admin on local workstation.
- Server hosted remotely (e.g., VPS, container, or bare metal).
- Both share a common Git remote.
- Admin pushes commits; server pulls updates.

### Scenario C: Multi-Instance Deployment
- Multiple WhisperCMS servers (edge nodes) clone from the same Git repository.
- Each instance serves identical content but operates independently.
- Suitable for high-availability or CDN-style distribution.
- SQLite databases remain local per instance; Git ensures eventual consistency.

## 7.7 Container and Cloud Deployment
**Summary:** WhisperCMS Server can be containerized with minimal dependencies.

### Containerization
- Container contents:
	- Compiled server binary.
	- Site directory mounted for the Git clone and SQLite.
	- Mounted configuration for the local instance settings.
- Extension modules are not built into the image. They arrive with the Git repository.

### Cloud Hosting
- **Stateless container** model: each instance pulls Git updates and serves locally.
- **Persistent storage**: use mounted volumes for Git repo and SQLite.
- **Scaling**: horizontal scale-out with a shared Git remote ensures consistency.
- **Monitoring**: expose tracing data and health checks over HTTP endpoints.

## 7.8 Agent and Model Deployment
**Summary:** Agents are deployed as part of their extensions. Models are external and optional.

- **Agents:** an agent is part of its extension's WebAssembly module. Deploying an agentic extension is no different from deploying any other extension.
- **Agent runtime:** part of the core, so it is present in every runtime that hosts extensions. On a server it runs outside the request/response cycle.
- **Model endpoint:** external to the core, reached only through the model gateway. It may be on the same machine or a remote service.
- **Credentials:** held by the secrets store of the runtime that executes the agent task; never exposed to extensions.
- **Unavailability:** if the model endpoint cannot be reached, agent tasks do not complete. Content delivery and administration are unaffected.

### Open Points
These follow from hosting agents in the core and are not yet decided:
- **Where agent tasks run.** Durable agent results are Git commits. Whether a server instance may create and push such commits, or whether agent tasks with durable results are limited to the desktop runtime, is undecided.
- **Multi-instance deployments.** Instances are operationally autonomous and are not coordinated. How agent tasks are prevented from running redundantly on several instances is undecided.

## 7.9 Security and Deployment Boundaries
**Summary:** Deployment boundaries reinforce WhisperCMS’s architectural safety priorities.

| Boundary | Description |
| -------- | ----------- |
| **Git Boundary** | The only synchronization channel between admin and server. No RPC or REST APIs. |
| **Ingress Boundary** | All external HTTP requests validated by the ingress controller before routing. |
| **Extension Boundary** | Plugins and themes run in WebAssembly sandboxes and cannot access system files or sockets. |
| **Model Boundary** | Models are reached only through the model gateway, only by agent tasks, and never from the request path. |
| **Desktop Boundary** | The admin UI is isolated from the backend and cannot invoke privileged operations directly. |
| **Secret Boundary** | Credentials are restricted to specific service layers (never exposed to extensions). |

## 7.10 Summary
**Summary:** WhisperCMS’s deployment strategy emphasizes safety, determinism, and simplicity.
- **Server:** Standalone Rust binary that hosts extensions in WebAssembly sandboxes.
- **Desktop:** Local-first application managing Git-backed configuration.
- **Git:** Acts as the synchronization, audit, and distribution mechanism, including for extension modules.
- **Optional Marketplace:** Distributed as a separate Git source.
- **Optional Model Endpoint:** Used only by agent tasks.
- **Deployment Model:** Scales horizontally with immutable version control as truth.

**Result:**
A reproducible and decentralized deployment model in which neither extensions nor models add a deployed service to the request path.
