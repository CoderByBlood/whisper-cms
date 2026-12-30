# 01 Introduction and Goals
## What is WhisperCMS?
WhisperCMS is a modern content management system designed with the lessons of WordPress in mind but rebuilt for today’s needs. It is secure by design, with strict boundaries between core, plugins, and themes to ensure that extensions never compromise safety. Every part of the system is built on the principle that user data and system integrity come first.

At the same time, WhisperCMS embraces modern approaches to content creation and publishing. Instead of carrying forward legacy assumptions, it favors clean, structured content models, human-readable formats, and editing experiences that feel natural for both authors and developers. This balance makes it, at its core, a content engine for building and managing content-driven sites that is flexible without sacrificing safety.

## Why WhisperCMS Should Exist
For over two decades, PHP has enabled the rise of the modern web by making it easy to build and deploy dynamic sites. WordPress, in particular, became the dominant content management system by leveraging PHP’s accessibility and flexibility. But the same characteristics that fueled its growth — untyped code, global state, and arbitrary file execution — also created deep, systemic safety and maintenance challenges that have only grown more severe with time.

WhisperCMS exists to address these challenges head-on:
1. Safety first: WordPress powers 40%+ of the web but is constantly under security strain. WhisperCMS re-imagines safety from the ground up: sandboxed plugin execution, declarative admin UI components, and no arbitrary code injection.
2. Modern developer ergonomics: Legacy CMSs are tied to dynamically typed languages, global state, and string-based hooks. WhisperCMS embraces strongly typed APIs, predictable extension points, and a declarative approach to building functionality.
3. Performance at scale: From day one, WhisperCMS is designed to minimize overhead and make it easier to build performant systems without resorting to caching layers or unsafe shortcuts.
4. User experience parity with WordPress: Non-technical users expect a familiar workflow: install plugins, change themes, write content, publish. WhisperCMS delivers this UX while rethinking the unsafe assumptions behind it.
5. Extensible but contained: Instead of bloating the core with every possible feature, WhisperCMS pushes functionality into plugins and themes, but with strong contracts: safety boundaries, validated markup, and supervised lifecycles.

## Audience & Scope
WhisperCMS is designed for individuals and organizations who currently rely on WordPress but want a safer and faster option. It is operated by technically oriented people — developers or teams comfortable managing hosting, extensions, and deployment — while authoring and everyday administration stay clear and predictable for non-technical users. It is not a turnkey builder like Weebly or Squarespace; it is a content engine for those who need control, extensibility, and long-term resilience.

The first public launch is aimed at agencies and organizations that want to leave WordPress with sites made mostly of content. Technical teams that work with Git already are the first testers, with a test version (feature 116) and a preview (feature 106) before the admin client exists, not the main audience.

It is not yet for shops, paid memberships and newsletters, or editing one text together at the same time. Plugins may cover some of it later.

## Value Proposition & Mission
The current CMS landscape forces a tradeoff:
- WordPress offers reach and flexibility, but safety suffers.
- Headless frameworks offer control and modern tech stacks, but they bypass entire classes of safety and performance concerns.

WhisperCMS exists to bridge those gaps:

> **Nobody can change your site over the internet.** Every change is a signed commit, and your server checks who made it and whether they may. Plugins run locked in, with only the rights you gave them.

This holds as long as the keys of those who may sign, and the server's own machine, are in safe hands.

It provides the workflows users expect while refusing the compromises that have plagued past systems. For site owners, this is meant to bring fewer updates driven by security crises, faster sites under real-world traffic, and tools that stay stable over time.

### Mission and Public Claims
To be the safest and fastest CMS is the mission of the project, by which it decides (constitution, Mission). It is a goal, not a claim. In public, WhisperCMS says only what others can check:
- What is said of safety names a property of the architecture, and what it assumes.
- Nothing is compared with other systems without a published measurement that others can repeat (feature 107).
- Nothing is promised about AI agents with restricted rights before features 95 and 105 are built. Until then, commits are checked by path only.

## Content Philosophy
WhisperCMS is built on the belief that content should outlive technology choices. This means:
- Durable: Content is stored in human-readable formats that will remain accessible years from now.
- Portable: Content should never be trapped inside WhisperCMS; migration and interoperability are always possible.
- Structured: Metadata and hierarchy are treated as first-class citizens, not bolted on after the fact.

By keeping content clean and structured, WhisperCMS ensures that publishing tools and presentation layers can evolve without breaking the foundation.

## Content Engine, Not Framework
WhisperCMS is not a framework or a site builder. It is a content engine:
- A system for modeling, storing, and publishing structured content.
- A safe runtime for running extensions (plugins and themes).
- A boundary-driven content engine where functionality and presentation are cleanly separated.

By calling it a content engine, we emphasize that it is both foundational and extensible, but not a generic toolkit or a limited website builder.