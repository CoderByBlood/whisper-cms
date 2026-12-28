/**
 * The WhisperCMS extension SDK for AssemblyScript: the typed events and commands of host interface
 * 0.3.16, and the theme API (specs/024-extension-sdk/contracts/sdk-assemblyscript.md,
 * specs/025-theme-runtime/contracts/sdk-assemblyscript.md).
 *
 * A plugin's `assembly/index.ts` exports a function for each event that it handles, named after
 * it: `requestReceived`, `contentResolved`, `responseAnswering`, `responseSent`, `systemStarted`,
 * `systemStopping`, `contentChanged`; and `start`, if it has one. It, and a theme, can also export `sitemap` and
 * `sitemapAdditions`, whose types are in `@whispercms/sdk/sitemap`. What the function of an endpoint is told and answers is in
 * `@whispercms/sdk/endpoint`; what is asked of the services of others and told to the function `onOutcome`
 * is in `@whispercms/sdk/service`. The settings that `whispercms.settings` of its `package.json` declares are in
 * `assembly/settings.ts`, which the build writes. A theme's exports a function for each route: `home`,
 * `post`, `page`, `authorArchive`, `dateArchive`, `search`, `notFound`, and `fallback`, which every theme has, and
 * those that `whispercms.routes` of its `package.json` binds. `whisper extension build` does the rest.
 */

/**
 * The versions of the host interface that this SDK works with. That of a plugin that proposes something
 * is `^0.3.2`, that of one that emits events or listens to other plugins `^0.3.3`, that of one with
 * endpoints `^0.3.4`, that of one that calls services `^0.3.5`, that of one with settings `^0.3.6`, that
 * of a theme with the route `search` `^0.3.7`, that of a theme with a route for feeds `^0.3.8`, and that
 * of a theme that says something about its templates `^0.3.9`, and about menus `^0.3.11`,
 * and that of a plugin that reads published content, and of one that decides about the sitemap, `^0.3.15`, and that of one that hears of changed content, `^0.3.16`, which `whisper extension build` writes by itself. On a host of before feeds or menus, nothing that a plugin adds to
 * them is taken.
 */
export const HOST_INTERFACE: string = "^0.3";

export { Level, Logged, log } from "./log";
export {
  ContentChange,
  ContentChanged,
  ContentResolved,
  RequestHeaders,
  RequestReceived,
  ResponseAnswering,
  ResponseHeaders,
  ResponseSent,
  SystemStarted,
  SystemStopping,
  events,
} from "./events";
export { Element } from "./element";
export {
  LinkDetails,
  Load,
  Menu,
  MenuItem,
  Place,
  Proposed,
  Script,
  TextPlace,
  When,
  Widget,
  propose,
} from "./propose";
export { Emitted, PluginValues } from "./plugin-events";
export { SettingValue, grantsSettings, readSetting } from "./setting";
export { Answer, Fields, Values } from "./answer";
export {
  Around,
  Feed,
  Feeds,
  FieldValue,
  Found,
  Html,
  Item,
  Link,
  Listing,
  ListingLink,
  Media,
  Medium,
  MenuEntry,
  MenuState,
  Named,
  Period,
  PostsPage,
  Request,
  SiteFacts,
  Term,
  Variant,
} from "./theme";
export { Items, site } from "./site";
