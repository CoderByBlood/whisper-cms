# 03 Context and Scope
## Extensions: Plugins and Themes
Extensibility is central to WhisperCMS, but never at the expense of security. It organizes add-ons into the category of extensions, which come in two types: plugins and themes. Extensions are architected with enforced boundaries that prevent them from compromising security or system integrity.
- Plugins extend and modify functionality without altering how content is presented.
- Themes own the site's page routes, request handling, and presentation. Exactly one theme, named in `site.toml`, shows a site. Without one, or while it fails, visitors get the same content on built-in pages of WhisperCMS (AD-096). WhisperCMS comes with one, `whispercms/default`, which a new site is shown with unless its owner says otherwise (AD-132).
- Boundaries are enforced so that extensions cannot bleed across responsibilities. Plugins do not take over presentation, and on a server they change only operational data of their own, through the core and with an approval.

This separation is central to keeping the system predictable and safe, while still giving developers powerful ways to extend behavior.

## Neighbouring Systems
A server speaks to few others, and each can fail without taking the site away from visitors.

| Neighbour | What is exchanged | When it fails |
| --------- | ----------------- | ------------- |
| **Visitors' browsers** | Requests and answers, encrypted unless both are on one machine or a named proxy encrypts (AD-070). | — |
| **Services that call** (optional) | Messages to endpoints of plugins, such as that an order was paid, each with a proof that the server checks (AD-107), and requests for data, such as a calendar. | The site is as before; most services send again later. |
| **Services that plugins call** (optional) | Calls of plugins to hosts that the policy grants, such as to send an email or to ask a model, with a key that only WhisperCMS has (AD-109, AD-112). | Calls are repeated or fail, and the plugin is told. Pages do not wait for them; an endpoint that waits for one answers later, by at most 3 seconds. |
| **Proxy in front of the server** (optional) | The visitors' requests with their addresses, in plain text inside the operator's own network. | Visitors get no answer. |
| **Git remote** | Content, configuration, and extensions. A server only reads from it. | The server stays at its last verified commit. |
| **Certificate authority** (optional) | By default Let's Encrypt, through the ACME protocol: the site's host names, proofs that they lead to this server, and certificates (AD-072). Every certificate is entered in public lists. | The certificate in use stays until it ends, after a third of its life with attempts; only a first start needs the authority. |
| **Git host** (optional) | New commits, fetched by `whisper pull` or after a notice, and at a start the question whether there are any. The host may send notices of a push, each with a proof that the server checks; nothing else in them is read (AD-162). | The site is served as it is. After a notice the server tries again for about an hour. |
| **Proxy on the way out** (optional) | The names of the hosts that the server asks for: services of plugins and the certificate authority, encrypted from the server to them (AD-113). | Calls and new certificates fail; nothing goes around it. |
| **Telemetry collector** (optional) | Metrics and spans. | They are lost. |
| **Model endpoint** (optional) | Requests of agent tasks, never of the request path. | Agent tasks wait or fail. |

## Functionally Out of Scope
The WhisperCMS Architecture Specification defines the core functional boundaries of the platform — what WhisperCMS must do to operate safely, extensibly, and predictably. However, it also delineates a large body of functionality that is explicitly excluded from the platform’s core responsibilities. These out-of-scope functions may exist in the broader ecosystem (as extensions, companion tools, or integrations) but are not part of the WhisperCMS core or its architectural guarantees.
### 1. Marketing, Commerce, and Membership Features
WhisperCMS is a content management system, not a digital experience or e-commerce platform. Features such as cart management, checkout, payments, membership tiers, or subscription handling are intentionally excluded. These can be implemented as extensions or external integrations but will never be part of the core system.
### 2. Editorial Workflow Automation
While the architecture supports drafting, publishing, and versioning, it does not implement full editorial workflows such as multi-step approvals, content assignment, or task automation. These belong to higher-level product layers or third-party extensions. Drafting and review are handled through Git branches and promotion between them, not through core content states; the system provides those primitives (branches, versioning, events) but not the workflow logic itself.
### 3.  Media Asset Management
WhisperCMS delivers the files that a site keeps in its own `media/` folder, checks the media that content names, and requires a text for every picture (AD-151). Media that are kept elsewhere stay with their service: a media provider plugin says how their addresses are made, and visitors load them from there (AD-150). Adding files to a service, resizing, transcoding, tagging, and other Digital Asset Management (DAM) are done with the service's own tools, or through its plugin where that offers it. WhisperCMS neither stores nor copies what a service holds, and never passes it on.

WhisperCMS writes what search engines and browsers ask a site for: the sitemap, `robots.txt`, canonical addresses, and the site's icon (AD-153, AD-154). It tells no search engine of a change and calls none. Descriptions of pages, previews for social networks, and structured data are the work of plugins, which can read published content for that (AD-157).
### 4. Advanced Recommendation Engines
The architecture provides structured content and queryable metadata. It includes a basic full-text search of the site (AD-119 to AD-122) and feeds of what is new (AD-124 to AD-129). While its data enables implementations to add semantic ranking and basic personalization, it does not define or include advanced personalization or AI-assisted content recommendation. Implementations may add these capabilities through external search backends or specialized extensions.
### 5. Analytics, Reporting, and Dashboards
Observability and metrics are supported at the operational level, such as counts and times of requests, but not the business intelligence level. There are no reports of the site's traffic. WhisperCMS does not produce editorial analytics or engagement metrics. These are integration surfaces for external tools, not core platform functions.
### 6.  Localization, Internationalization, and Multilingual Workflows
The architecture is language-agnostic and locale-independent. It defines no conventions for translating or versioning content across locales. Multi-language publishing can be implemented through content structures or extensions, but it is not a core concern of the platform.
### 7.  User Management Beyond Administrative Access
Only administrative and system-level identities are within architectural scope. End-user authentication, registration, or profile management (e.g., “site visitors” or “members”) are out of scope. Extensions can add authentication layers or integrate with identity providers, but the core system remains focused on admin, machine, and extension identities.
### 8. SEO, Marketing Optimization, and Social Integrations
WhisperCMS does not directly implement SEO tools, meta tag generators, or social network publishing APIs. The system provides structural clarity and routing predictability so these can be layered on externally or via extensions.
### 9. Live Editing Interfaces
While the architecture supports themes and content administration, it does not define an interactive live editor, drag-and-drop builder, or visual composer. Those are considered user experience layers that may be built atop the architecture but are not part of it.
### 10. AI-Assisted Authoring or Automation
WhisperCMS does not include AI-based content generation, tagging, or moderation in its core. WhisperCMS hosts agents that belong to agentic extensions — its agent runtime, model gateway, and extension host provide scheduling, model access mediation, and enforcement — but the core contains no intelligence of its own. AI capabilities may be introduced as agentic extensions subject to the same isolation, capability, and sandbox constraints as all other untrusted logic.
### 11. External API Aggregation or Federated Content Sources
WhisperCMS does not act as a gateway or integrator for external APIs, other sites' feeds, or third-party data sources. It publishes feeds of its own content (AD-126). While extensions may fetch and transform external data, the core system itself does not manage synchronization, federation, or remote data pipelines.
### 12. Workflow Orchestration Across Sites or Tenants
Multi-tenancy ensures isolation, not coordination. WhisperCMS does not provide tools for synchronizing or managing multiple tenants, sites, or environments in a unified workflow. Each tenant or instance is operationally autonomous.

### Summary
Functionally, WhisperCMS defines how content, configuration, and extension logic are structured, isolated, and governed — but it deliberately avoids taking a position on what business functions those capabilities enable. It provides a secure, extensible substrate for any content-centric domain (blogs, docs, marketing, internal systems) without embedding assumptions about commerce, marketing, analytics, or editorial workflows.

Put simply:
> WhisperCMS is not a product suite — it is an architectural core for safely running and composing content-driven systems.
