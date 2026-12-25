/**
 * The elements that a plugin can add to feeds (specs/031-feeds/contracts/host-interface.md, *Elements*).
 */

import { Fields, Values } from "./answer";

/**
 * An element of a feed, with a function for each that the host takes. WhisperCMS writes it as the format of the
 * feed has it, and leaves out one that the format does not have. The host refuses one at a place where it does not
 * belong.
 */
export class Element {
  /** Its text, if it has one. */
  private text: string | null = null;
  /** Its attributes, if it has any. */
  private attributes: Fields | null = null;
  /** The element inside it. */
  private child: Element | null = null;

  /** The element `name`. */
  constructor(private name: string) {}

  /** The element `name` with `text`. */
  private static of(name: string, text: string): Element {
    const element = new Element(name);
    element.text = text;
    return element;
  }

  /** The same element, with the attribute `name`, one of those that the documentation lists for it. */
  attribute(name: string, value: string): Element {
    let attributes = this.attributes;
    if (attributes == null) {
      attributes = new Fields();
      this.attributes = attributes;
    }
    attributes.set<string>(name, value);
    return this;
  }

  /** Adds what this says to `fields`. */
  describe(fields: Fields): Fields {
    fields.set<string>("element", this.name);
    const text = this.text;
    if (text != null) fields.set<string>("text", text);
    const attributes = this.attributes;
    if (attributes != null) fields.set<Fields>("attributes", attributes);
    const child = this.child;
    if (child != null) {
      const children = new Values().add<Fields>(child.describe(new Fields()));
      fields.set<Values>("children", children);
    }
    return fields;
  }

  /** Where the feed's hub is, which tells readers about changes. For a feed. */
  static hub(href: string): Element {
    return new Element("link").attribute("rel", "hub").attribute("href", href);
  }

  /** Whose the content is; `rights` in Atom. For a feed. */
  static copyright(text: string): Element {
    return Element.of("copyright", text);
  }

  /** The picture of the feed; `logo` in Atom. For a feed. */
  static image(url: string): Element {
    return new Element("image").attribute("url", url);
  }

  /** How many minutes readers may keep it. RSS only. For a feed. */
  static ttl(minutes: u64): Element {
    return Element.of("ttl", minutes.toString());
  }

  /** How often it changes: `hourly`, `daily`, `weekly`, `monthly`, or `yearly`. For a feed. */
  static updatePeriod(period: string): Element {
    return Element.of("sy:updatePeriod", period);
  }

  /** How many times it changes in each period. For a feed. */
  static updateFrequency(times: u64): Element {
    return Element.of("sy:updateFrequency", times.toString());
  }

  /** A category of Apple's list. Podcasts are in RSS only. For a feed. */
  static itunesCategory(text: string): Element {
    return new Element("itunes:category").attribute("text", text);
  }

  /** `episodic` or `serial`. For a feed. */
  static itunesType(kind: string): Element {
    return Element.of("itunes:type", kind);
  }

  /** Where the podcast is from now on. For a feed. */
  static itunesNewFeedUrl(url: string): Element {
    return Element.of("itunes:new-feed-url", url);
  }

  /** The UUID of the podcast. For a feed. */
  static podcastGuid(uuid: string): Element {
    return Element.of("podcast:guid", uuid);
  }

  /** What the podcast is, such as `podcast` or `music`. For a feed. */
  static podcastMedium(medium: string): Element {
    return Element.of("podcast:medium", medium);
  }

  /** A category of Apple's list and one inside it, such as `Leisure` and `Hobbies`. For a feed. */
  static itunesSubcategory(text: string, inner: string): Element {
    const element = Element.itunesCategory(text);
    element.child = Element.itunesCategory(inner);
    return element;
  }

  /** That no more episodes come. For a feed. */
  static itunesComplete(): Element {
    return Element.of("itunes:complete", "Yes");
  }

  /** Whether other platforms may not import the podcast. For a feed. */
  static podcastLocked(locked: bool): Element {
    return Element.of("podcast:locked", locked ? "yes" : "no");
  }

  /** The file of the entry, such as the sound of an episode, with its length in bytes. For entries. */
  static enclosure(url: string, length: u64, mediaType: string): Element {
    return new Element("enclosure")
      .attribute("url", url)
      .attribute("length", length.toString())
      .attribute("type", mediaType);
  }

  /** A file of the entry. For entries. */
  static mediaContent(url: string): Element {
    return new Element("media:content").attribute("url", url);
  }

  /** A small picture of the entry. For entries. */
  static mediaThumbnail(url: string): Element {
    return new Element("media:thumbnail").attribute("url", url);
  }

  /** What the files show. For entries. */
  static mediaDescription(text: string): Element {
    return Element.of("media:description", text);
  }

  /** Who made the files. For entries. */
  static mediaCredit(text: string): Element {
    return Element.of("media:credit", text);
  }

  /** How long the episode is: seconds, or `[h:]mm:ss`. For entries. */
  static itunesDuration(duration: string): Element {
    return Element.of("itunes:duration", duration);
  }

  /** The number of the episode. For entries. */
  static itunesEpisode(number: u64): Element {
    return Element.of("itunes:episode", number.toString());
  }

  /** The number of the season. For entries. */
  static itunesSeason(number: u64): Element {
    return Element.of("itunes:season", number.toString());
  }

  /** `full`, `trailer`, or `bonus`. For entries. */
  static itunesEpisodeType(kind: string): Element {
    return Element.of("itunes:episodeType", kind);
  }

  /** Where what is said is written. For entries. */
  static podcastTranscript(url: string, mediaType: string): Element {
    return new Element("podcast:transcript").attribute("url", url).attribute("type", mediaType);
  }

  /** Where the chapters are. For entries. */
  static podcastChapters(url: string, mediaType: string): Element {
    return new Element("podcast:chapters").attribute("url", url).attribute("type", mediaType);
  }

  /** The number of the season, which can have the attribute `name`. For entries. */
  static podcastSeason(number: u64): Element {
    return Element.of("podcast:season", number.toString());
  }

  /**
   * The number of the episode, such as `3` or `3.5`, which can have the attribute `display`. For entries.
   */
  static podcastEpisode(number: string): Element {
    return Element.of("podcast:episode", number);
  }

  /**
   * A link with the relation `alternate`, `related`, `license`, `payment`, or `via`. For a feed and for
   * entries.
   */
  static link(rel: string, href: string): Element {
    return new Element("link").attribute("rel", rel).attribute("href", href);
  }

  /** What it is about. For a feed and for entries. */
  static category(words: string): Element {
    return Element.of("category", words);
  }

  /** Who made it. For a feed and for entries. */
  static creator(text: string): Element {
    return Element.of("dc:creator", text);
  }

  /** What it is about, as Dublin Core has it. For a feed and for entries. */
  static subject(text: string): Element {
    return Element.of("dc:subject", text);
  }

  /** Whose it is. For a feed and for entries. */
  static rights(text: string): Element {
    return Element.of("dc:rights", text);
  }

  /** Who made it. Podcasts are in RSS only. For a feed and for entries. */
  static itunesAuthor(text: string): Element {
    return Element.of("itunes:author", text);
  }

  /** The title for podcasts. For a feed and for entries. */
  static itunesTitle(text: string): Element {
    return Element.of("itunes:title", text);
  }

  /** The subtitle for podcasts. For a feed and for entries. */
  static itunesSubtitle(text: string): Element {
    return Element.of("itunes:subtitle", text);
  }

  /** The summary for podcasts. For a feed and for entries. */
  static itunesSummary(text: string): Element {
    return Element.of("itunes:summary", text);
  }

  /** The picture for podcasts. For a feed and for entries. */
  static itunesImage(href: string): Element {
    return new Element("itunes:image").attribute("href", href);
  }

  /** Whether it is not for children. For a feed and for entries. */
  static itunesExplicit(explicit: bool): Element {
    return Element.of("itunes:explicit", explicit ? "true" : "false");
  }

  /** Where to support it. For a feed and for entries. */
  static podcastFunding(text: string, url: string): Element {
    return Element.of("podcast:funding", text).attribute("url", url);
  }

  /** Who takes part. For a feed and for entries. */
  static podcastPerson(name: string): Element {
    return Element.of("podcast:person", name);
  }

  /** Where it is about, or made. For a feed and for entries. */
  static podcastLocation(name: string): Element {
    return Element.of("podcast:location", name);
  }

  /** Its licence. For a feed and for entries. */
  static podcastLicense(name: string): Element {
    return Element.of("podcast:license", name);
  }

  /** Text for machines. For a feed and for entries. */
  static podcastTxt(text: string): Element {
    return Element.of("podcast:txt", text);
  }

  /** That it is not listed in Apple's directory. For a feed and for entries. */
  static itunesBlock(): Element {
    return Element.of("itunes:block", "Yes");
  }
}
