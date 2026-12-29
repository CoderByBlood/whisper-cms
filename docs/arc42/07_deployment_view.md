# 07 Deployment View
## 7.1 Overview
**Summary:** WhisperCMS uses a hybrid deployment architecture combining local-first administration, Git-based synchronization, and isolated server runtimes.

The system consists of two primary deployable artifacts:

1. **WhisperCMS Server** – hosts content delivery, extension execution, and public site rendering on macOS, Windows, and Linux.
2. **WhisperCMS Admin Client** – provides a native, local-first, offline-capable administration and authoring environment on macOS, Windows, Linux, Android, iOS, and iPadOS.

These two components communicate only through **Git repositories**, not through direct API calls — including change-proposal review, which travels on a dedicated review branch.
Git serves as the **synchronization and audit boundary**, ensuring all configuration and content are versioned and verified.

The admin client, updates while a server runs, the operational store, the extension data store, the review branch, and agents are planned. [5.1](05_building_block_view.md#planned-parts) lists each with its feature.

Extensions are not deployed as separate processes or services. They are signed WebAssembly modules that arrive with the Git repository and run inside the sandboxes of the runtime that hosts them.

A **model endpoint** is an optional external dependency. It is used only by agent tasks and never by the request/response cycle.

Deployment is described by role. Technology selections are recorded in sections 04 and 09.

## 7.2 Deployment Context
**Summary:** The deployment context defines how WhisperCMS interacts with users, external services, and infrastructure boundaries.

**Key Concept:**
Git acts as the **delivery and control channel** between admin and server, replacing traditional REST or RPC interfaces.

### External Dependencies
| Dependency | Required | Used By | Purpose |
| ---------- | -------- | ------- | ------- |
| **Git remote** | For synchronization between machines. | Server, Admin Client | Carries content, configuration, extensions, and the review branch. |
| **Extension marketplace** | No. | Admin Client | Extension discovery. |
| **Model endpoint** | No. | Agent tasks | Model interaction for agentic extensions. |
| **Extension-chosen services** | No. | Extensions with a granted outbound network capability | Services such as email delivery or media storage and delivery, provided by extensions. |
| **Telemetry collector** | No. | `whisper` binaries | Receives metrics, and optionally spans, pushed over OTLP/HTTP (AD-043). Runs on the same host until TLS is supported (TD-14); it may forward elsewhere over TLS. |

## 7.3 WhisperCMS Server Deployment
**Summary:** The server is a standalone Rust binary that runs the ingress controller, the web server, the core, and its runtime adapters (extension host, template engine, agent runtime), connected to Git and its embedded data stores.

![WhisperCMS Server Deployment](../diagrams/structurizr-WhisperCMS-Deployment-Server.svg)
![WhisperCMS Server Deployment Key](../diagrams/structurizr-WhisperCMS-Deployment-Server-key.svg)

### **Runtime Components**
| Component | Description |
| --------- | ----------- |
| **Binary** | Compiled Rust executable containing the core and the server adapters. |
| **Ingress Controller** | Edge layer for request validation and forwarding. |
| **Web Server** | Hosts routes mapped to active Theme handlers. |
| **Content Index** | Derived embedded store for indexing, queries, and search; rebuildable from Git. |
| **Operational Store** | Planned (feature 57): authoritative embedded store of the site for change proposals, decisions, the audit log, visitor personal data, and operational settings. |
| **Extension Data Store** | Planned (feature 60): authoritative embedded store for host-provided per-extension data. |
| **Local Storage** | For the Git clone, content, and templates. Files of `media/` in the repository are delivered by the server itself from a cache (`cache/media/`), which each start empties; other media are stored and delivered by media provider extensions. |
| **Extension Sandboxes** | WebAssembly sandboxes, hosted by the server process, that run plugin and theme modules. |
| **Agent Runtime and Model Gateway** | Planned (features 67 and 68): host agent tasks and mediate model access; idle when no agentic extension is installed. |
| **Policy Engine** | Enforces runtime authorization rules. |
| **Secrets Store** | Authoritative, per-instance encrypted file, `secrets/store` in the site directory beside the Git clone and never in Git, holding this instance's credentials (AD-047). Its protection key is kept apart from it (see Persistence). |

### **Deployment Environment**
- **Host:** bare metal, virtual machine, or container.
- **Operating system:** macOS, Windows, or Linux.
- **Networking:**
  - Inbound on one configurable address (`server.listen`), by default only for the same machine, in one of four ways (AD-070, [docs/guide/https.md](../guide/https.md)):

    | Way | Who can reach it | Who encrypts |
    | --- | ---------------- | ------------ |
    | Same machine | this machine only, such as a proxy on it | nobody; nothing leaves the machine |
    | Own certificate | everyone | the server, with files it looks at again every 30 seconds |
    | Automatic certificate | everyone, also on the ports 443 and 80 from the internet | the server, with a certificate it obtains and renews |
    | Behind a proxy | the machines in `server.trusted_proxies` | the proxy; the operator answers for the network between |

  - With a certificate, a second, plain port (`server.http_listen`, usually 80) only leads to HTTPS and shows proofs to the authority.
  - A proxy names the visitor in `X-Forwarded-For`, which the server believes only from the machines in `server.trusted_proxies`, by default its own (AD-069).
  - Outbound HTTPS to the certificate authority, only for an automatic certificate.
  - Outbound access to remote Git repositories, and, from feature 59 on, pushes to the review branch.
  - Outbound access to a model endpoint, only where agent tasks with a granted model capability run.
  - Outbound access for extensions only through the capability-gated outbound network service.
  - Optional outbound OTLP/HTTP to a telemetry collector on the same host; another host only when explicitly allowed (TD-14).
- **Persistence:**
  - Git repository cloned to local storage by `whisper pull`, from a local path (which needs the `git` program installed) or an `https://` address; SSH addresses are refused for now (TD-17). A private remote needs its token stored as `git.remote.token` for the instance's environment; a self-hosted server with a private certificate authority is trusted through the `repository_certificate` setting. Each instance's settings also name its `trusted_commit`, which the operator copies from a source they trust; every later commit is verified from there.
  - Extension packages in `extensions/<publisher>/<name>/` in the repository, byte for byte as their publishers signed them. `whisper extension install` writes them there, with its own notes in `.git/whisper/install/`.
  - Content index in `index/` in the site directory: a numbered folder of files that `tantivy` writes for each instance (AD-118, AD-168), and the file `present`, which names the one to use. It is derived: never backed up, deletable at any time, and rebuilt by `whisper rebuild-index` from the checked-out commit. Any process may read it at any time, also while a server runs; one at a time rebuilds it, and another that tries gets exit status 75.
    It also has the finished sitemap. A server writes it after its start if nothing that fits is there, and later when something changed, on a thread of its own; requests only read it (AD-153). It is in a folder of its own, `sitemap/` beside the content, so that writing it holds up no new content (AD-163).
  - `serve.lock` in the site directory, which the running server holds: a second server on the same site directory gets exit status 75. The system frees it when the process ends.
  - Operational store in `ops/` in the site directory, authoritative. So far it is two files. `told.toml` has up to where the plugins of this server were told of changed content, and `served.toml` the commit that was served last. Back them up by copying the folder, and put it back while no server runs. Without them, plugins are not told what changed before the next start, and a start cannot come back to the last commit. Each server has its own, and they stay files (AD-175). The operational store of the site (feature 57) and the extension data store (feature 60) are planned.
  - Secrets store in `secrets/` in the site directory, owner-only on Unix. With an automatic certificate it also holds that certificate, its key, and the account at the authority, so several servers for one name each have their own. It is authoritative and belongs to the instance, not the site: each instance holds only its own environments' credentials, and it is never replicated to other instances. Back it up, and back up its protection key separately.
  - Protection key: on a server, in a key file outside the site directory that only its owner can read (`secrets.key = "file"`), or in the `WHISPER_SECRETS_KEY` variable (`"environment"`). Where the host has a user session with a credential store, the platform store also works (`"platform"`).
- **Configuration:** local instance settings identify the repository and the site directory.

#### All stored data, and to whom it belongs

| Belongs to | Data | Where | If it is lost |
| ---------- | ---- | ----- | ------------- |
| The site, in Git | Content, configuration, policies, extension packages | The repository | Clone it from the remote again |
| Nobody: derived | Content index and sitemap; media files of the present commit | `index/` and `cache/media/` in the site directory | Built again |
| The site, in one environment | Change proposals, decisions, the audit log, visitor personal data, operational settings (feature 57); data of extensions (feature 60) | The authoritative stores | Restore the backup |
| One server | What its plugins were told, and what it served last | `ops/told.toml`, `ops/served.toml` | Restore the backup; without one, nothing breaks (see above) |
| One server | Credentials, and an automatic certificate with its key and account | `secrets/`, with the protection key elsewhere | Restore the backup and the key, or store the credentials again |
| One server | Local instance settings, with the trusted commit | The settings file | Write it again |

Data of one server is never kept in a store of the site: servers that share the store would overwrite each other's (constitution IV.8, AD-175). Logs, metrics, and spans are no store; they do not replace the audit log.

### Lifecycle
`whisper serve` runs a server in the foreground, for a service manager to start, stop with `SIGTERM`, and check at `/_whisper/health`. It serves one environment of one instance.

1. Clone the Git repository at the first start, and verify commit signers at each.
2. Check the extension packages, their signatures first, and try each once in the sandbox; leave out those that fail.
3. Update the content index from repository content.
4. Start the ingress controller and web server.
5. Serve requests and dispatch events, each from one commit. Take up new commits: content in the present instance, and configuration, extensions, and policies by a second instance that takes its place (6.2).

Planned:

6. Feature 59: push change proposals that require human approval to the review branch, and pull administrators' decisions from it.

Blue-green updates briefly have two instances side by side in one process, so a host needs spare memory and disk space for a second one (R-19). Ports and connections stay.

## 7.4 WhisperCMS Admin Client Deployment
**Summary:** The admin client is a native application for desktop and mobile platforms whose user interface is separated from a trusted Rust backend.

![WhisperCMS Admin Client Deployment](../diagrams/structurizr-WhisperCMS-Deployment-AdminClient.svg)
![WhisperCMS Admin Client Deployment Key](../diagrams/structurizr-WhisperCMS-Deployment-AdminClient-key.svg)

The diagram shows desktop and mobile admin devices and no model endpoint. Whether admin clients run agent tasks is an open point (see 7.8). Admin clients hold no operational store; they review change proposals through the review branch.

### Deployment Characteristics
| Aspect | Description |
| ------ | ----------- |
| **Platform** | macOS, Windows, Linux, Android, iOS, iPadOS. |
| **Distribution** | Installable application for each platform: installers on desktop, app stores on mobile. |
| **Backend** | Rust backend containing the core; executes all privileged operations. `domain` and `application` are identical on every platform; platform differences live in adapters. |
| **Extension Sandbox** | WebAssembly sandbox for previews and extension configuration. On iOS and iPadOS, which prohibit JIT compilation, it runs without a JIT. It may reload when the administrator changes extensions or configuration. |
| **Frontend** | Admin UI that reaches the backend only through the UI-to-backend bridge. Meets WCAG 2.2 AA; localizable, including right-to-left layouts. |
| **Storage** | Local Git repositories on the user's machine. The instance's secrets store sits in the site directory; its protection key is in the platform's credential store: Keychain on macOS, iOS, and iPadOS, Credential Manager on Windows, and the Secret Service on Linux. Android uses a key file (TD-16), as every system will from feature 88 on. |
| **Connectivity** | Outbound access to remote Git repositories and, if enabled, the marketplace; no open network ports. |
| **Security Model** | The UI is isolated from file I/O; all privileged actions are routed through the backend. |

### Deployment Flow
1. User installs the WhisperCMS admin client for their platform.
2. On first run, the app asks for:
	- Repository location (local or remote).
	- Credentials for the remote repository.
	- Desired site directory.
3. The backend initializes the Git repo and writes the local instance settings.
4. User interface launches, rendering the admin console.
5. User performs local actions (enable plugins, configure themes, edit content).
6. Commits pushed to remote Git repository — propagating changes to the server.

**Result:**
The admin client operates fully offline on every platform, only requiring Git access for synchronization.

## 7.5 Git Repository Deployment
**Summary:** Git repositories form the integration and distribution boundary for configuration, content, and extensions.

### Repository Roles
| Repository | Purpose |
| ---------- | ------- |
| **Content Repository** | Stores site data, configurations, and approved user-generated content (without visitor personal data). |
| **Extension Repository** | Contains extension packages: manifests, WebAssembly modules, and theme templates and assets. |
| **Remote System-of-Record** | Centralized Git origin used for production deployment. |

Because Git is the only channel between admin and server, an extension module reaches a server through Git. The modules a server runs are therefore determined by the commit it has checked out, and a server checks out only commits whose signers it has verified.

### Example Branch Structure
| Branch | Purpose |
| ------ | ------- |
| **main** | Live production state. |
| **staging** | Pre-production review before promotion to main. |
| **preview** | Temporary branch for draft changes. |
| **review** | Pending change proposals and their decisions; exchanged between servers and admin clients and never served. |

Each branch is auditable; merges correspond to promotion events (e.g., staging → production). Editorial workflow — drafting, review, and publication — follows this branch promotion rather than core content states.

## 7.6 Deployment Scenarios
**Summary:** WhisperCMS supports three typical deployment topologies.

### Scenario A: Local-Only (Offline Mode)
- An admin client and the server run on the same machine (macOS, Windows, or Linux).
- Useful for single-user or development setups.
- Git repository is local; no network access required.
- Agent tasks that need a model can complete offline only if the model endpoint is on the same machine.

### Scenario B: Distributed Site
- Admin client on a workstation, tablet, or phone.
- Server hosted remotely (e.g., VPS, container, or bare metal).
- Both share a common Git remote.
- Admin pushes commits; server pulls updates, and both exchange change-proposal review through the review branch.

### Scenario C: Several Servers for One Site
- Multiple WhisperCMS servers (edge nodes) clone from the same Git repository.
- Each server serves identical content but operates independently.
- Suitable for high-availability or CDN-style distribution.
- Each server keeps its own content index, built from Git; Git ensures eventual consistency of content and configuration.
- How the servers share or replicate the authoritative stores, and which of them run scheduled events and agent tasks, is the operator's concern. WhisperCMS prescribes nothing, forwards nothing between servers, and replicates nothing (AD-174). By itself, each server emits its own events and runs its own agents, so plugins to which that matters have to deal with it.

## 7.7 Container and Cloud Deployment
**Summary:** WhisperCMS Server can be containerized with minimal dependencies.

### Containerization
- Container contents:
	- Compiled server binary.
	- Site directory mounted for the Git clone and the embedded data stores.
	- Mounted configuration for the local instance settings.
	- The secrets protection key, from a mounted secret file (`secrets.key = "file"`) or the `WHISPER_SECRETS_KEY` variable injected by the platform; never built into the image.
- Extension modules are not built into the image. They arrive with the Git repository.

### Cloud Hosting
- **Container** model: each instance pulls Git updates and serves locally; configuration changes roll out by starting a new container on the new commit and switching traffic to it (blue-green).
- **Persistent storage**: use mounted volumes for the Git repo and data stores. The content index may be discarded; the volumes of the operational store, extension data store, and secrets store must be backed up, and the secrets protection key backed up apart from them.
- **Scaling**: horizontal scale-out with a shared Git remote keeps content and configuration consistent. Everything else about it, such as how the authoritative stores are shared or replicated, is the operator's concern (AD-174).
- **Monitoring**: ask `/_whisper/health` whether the server accepts requests. Metrics, and spans if wanted, are pushed to a collector over OTLP/HTTP; no address of the server shows them (AD-043).

## 7.8 Agent and Model Deployment
**Summary:** Agents are deployed as part of their extensions. Models are external and optional.

- **Agents:** an agent is part of its extension's WebAssembly module. Deploying an agentic extension is no different from deploying any other extension.
- **Agent runtime:** a runtime adapter, present in every runtime that hosts agentic extensions. On a server it runs outside the request/response cycle.
- **Model endpoint:** external, reached only through the model gateway (`adapter-models`). It may be on the same machine or a remote service.
- **Agent results:** change proposals decided by the policy engine of the server that runs the task; those that require human approval reach administrators through the review branch.
- **Credentials:** held by the secrets store of the instance that executes the agent task and read only by the model gateway; never exposed to extensions.
- **Unavailability:** if the model endpoint cannot be reached, agent tasks do not complete. Content delivery and administration are unaffected.

### Resolved: Operational Store Placement
Servers hold the authoritative operational store, backed up; admin clients do not. Pending change proposals, without visitor personal data, are pushed by the server to the review branch, which is never served; admin clients pull it, administrators approve or reject by committing their decisions to that branch, and the server applies approved change proposals and records every decision in its audit log. There is no remote admin API (AD-028).

### Resolved: Several Servers for One Site
Scaling out is the operator's concern, with tools made for it. There is no primary server, no channel between servers, and no replication of our own (AD-174, which replaces AD-033).

### Open Points
This follows from hosting agents and is not yet decided:
- **Where agent tasks run.** Agent results are change proposals that become Git commits only after they are approved. Whether agent tasks may also run in admin clients, or are limited to servers, is undecided.

## 7.9 Security and Deployment Boundaries
**Summary:** Deployment boundaries reinforce WhisperCMS’s architectural safety priorities.

| Boundary | Description |
| -------- | ----------- |
| **Git Boundary** | The only synchronization channel between admin and server, including change-proposal review on the review branch. No RPC or REST APIs. A server serves only commits whose signers it has verified. |
| **Ingress Boundary** | All external HTTP requests validated by the ingress controller before routing. A header that names the visitor is believed only from a trusted proxy. |
| **Network Boundary** | What leaves the machine for visitors is encrypted by the server, or the server answers only the proxy that does. There is no setting for anything else (AD-070). |
| **Extension Boundary** | Plugins and themes are signed, run in WebAssembly sandboxes, and cannot access system files or sockets; outbound network access goes only through the capability-gated host service. |
| **Model Boundary** | Models are reached only through the model gateway, only by agent tasks, and never from the request path. |
| **Admin Client Boundary** | The admin UI is isolated from the backend and cannot invoke privileged operations directly. |
| **Secret Boundary** | Credentials stay in each instance's secrets store, outside Git, and are read only by trusted components ([8.2](08_crosscutting_concepts.md#82-safety-and-isolation) lists them). They are never exposed to extensions: no adapter, including the extension host, may depend on the store's adapter. |

## 7.10 Build and Verification Infrastructure
**Summary:** Every change is built and verified on GitHub-hosted runners before it reaches `main` (AD-039, AD-042).

| Node | Runner | Role |
| ---- | ------ | ---- |
| Linux CI | `ubuntu-latest` | `cargo xtask check` on a fresh checkout, timing tests and benchmarks included; merges the platforms' coverage; scheduled audit and mutation testing against `main` |
| macOS CI | `macos-latest` | `cargo xtask check` on a fresh checkout, without the timing tests and benchmarks |
| Windows CI | `windows-latest` | `cargo xtask check` on a fresh checkout, without the timing tests and benchmarks |

- Each platform's check runs on several machines at once, so that a run takes about 15 minutes: its tests in parts, whose coverage is merged and must be complete on that platform, and the other guardrails.
- On Linux, the timing tests run in jobs of their own, in a release build, at the same time as the other guardrails; five machines share them, each running one test at a time. On macOS and Windows they are run on demand, outside CI. The benchmarks run in another job on Linux, the only platform where their cost is counted (AD-063).
- Together the jobs run every guardrail, including builds of the admin-client crates for the Android targets, on Linux, and the iOS/iPadOS targets, on macOS. Tests on mobile emulators and simulators join from feature 41.
- The secrets adapter's tests use each runner's real credential store: the Keychain on macOS, Credential Manager on Windows, and on Linux a GNOME Keyring Secret Service, unlocked inside a private D-Bus session (`dbus-run-session`) that the check runs in.
- CI holds no deployment credentials and uses no stored secrets; only the scheduled jobs may write, and only issues.
- Nothing is deployed from CI: the server and admin client are built by their operators from a verified commit.

## 7.11 Summary
**Summary:** WhisperCMS’s deployment strategy emphasizes safety, determinism, and simplicity.
- **Server:** Standalone Rust binary for macOS, Windows, and Linux that hosts extensions in WebAssembly sandboxes.
- **Admin Client:** Local-first application on desktop and mobile managing Git-backed content and configuration.
- **Git:** Acts as the synchronization, audit, and distribution mechanism, including for extension modules and change-proposal review.
- **Optional Marketplace:** Distributed as a separate Git source.
- **Optional Model Endpoint:** Used only by agent tasks.
- **Deployment Model:** Scales horizontally with immutable version control as truth; configuration changes roll out by blue-green swap.

**Result:**
A reproducible and decentralized deployment model in which neither extensions nor models add a deployed service to the request path.
