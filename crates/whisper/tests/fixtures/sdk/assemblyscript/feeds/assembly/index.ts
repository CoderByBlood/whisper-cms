// Adds to feeds whatever a plugin can, and logs which feed each event is about. At `/every/<n>/` it proposes the
// sixteen elements after `n` times sixteen, of all that there are. The Rust fixture of the same name does the
// same (specs/031-feeds US9).

import {
  Element,
  Proposed,
  RequestReceived,
  ResponseAnswering,
  ResponseSent,
  TextPlace,
  When,
  log,
  propose,
} from "@whispercms/sdk";

// The most proposals of one handler.
const MOST: i32 = 16;

function ofFeeds(): Element[] {
  return [
    Element.hub("https://hub.example/"),
    Element.copyright("copyright"),
    Element.image("/x/a"),
    Element.ttl(60),
    Element.updatePeriod("daily"),
    Element.updateFrequency(2),
    Element.itunesCategory("itunes category"),
    Element.itunesType("serial"),
    Element.itunesNewFeedUrl("https://example.com/new/"),
    Element.podcastGuid("917393e3-1b1e-5cef-ace4-edaa54e1f810"),
    Element.podcastMedium("podcast"),
    Element.itunesSubcategory("Leisure", "Hobbies"),
    Element.itunesComplete(),
    Element.podcastLocked(true),
    Element.podcastLocked(false),
  ];
}

function ofEntries(): Element[] {
  return [
    Element.enclosure("/x/a", 1234, "audio/mpeg"),
    Element.mediaContent("/x/a").attribute("type", "image/png").attribute("medium", "image").attribute("width", "2").attribute("height", "1").attribute("duration", "3"),
    Element.mediaThumbnail("/x/a").attribute("width", "2").attribute("height", "1"),
    Element.mediaDescription("media description"),
    Element.mediaCredit("media credit"),
    Element.itunesDuration("1:02:03"),
    Element.itunesEpisode(3),
    Element.itunesSeason(3),
    Element.itunesEpisodeType("bonus"),
    Element.podcastTranscript("/x/a", "application/json").attribute("language", "de").attribute("rel", "captions"),
    Element.podcastChapters("/x/a", "application/json"),
    Element.podcastSeason(3).attribute("name", "One"),
    Element.podcastEpisode("3.5").attribute("display", "3b"),
  ];
}

function ofBoth(): Element[] {
  return [
    Element.link("related", "/x/a").attribute("type", "text/html").attribute("title", "More").attribute("hreflang", "de"),
    Element.category("category"),
    Element.creator("creator"),
    Element.subject("subject"),
    Element.rights("rights"),
    Element.itunesAuthor("itunes author"),
    Element.itunesTitle("itunes title"),
    Element.itunesSubtitle("itunes subtitle"),
    Element.itunesSummary("itunes summary"),
    Element.itunesImage("/x/a"),
    Element.itunesExplicit(true),
    Element.podcastFunding("podcast funding", "/x/a"),
    Element.podcastPerson("podcast person").attribute("role", "guest").attribute("group", "cast").attribute("img", "/x/p.png").attribute("href", "https://a.example/"),
    Element.podcastLocation("podcast location").attribute("rel", "subject").attribute("geo", "geo:1,2").attribute("osm", "R1").attribute("country", "DE"),
    Element.podcastLicense("podcast license").attribute("url", "https://a.example/"),
    Element.podcastTxt("podcast txt").attribute("purpose", "verify"),
    Element.itunesBlock(),
  ];
}

// Proposes the elements of the part `number` of all.
function every(number: i32): void {
  const feeds = ofFeeds().concat(ofBoth());
  const all = feeds.concat(ofEntries()).concat(ofBoth());
  const end = min((number + 1) * MOST, all.length);
  for (let at = number * MOST; at < end; at++) {
    if (at < feeds.length) propose.feed(all[at]);
    else propose.entry(all[at]);
  }
}

function tell(event: string, feed: string | null): void {
  log.info(event + "=" + (feed != null ? feed : "null"));
}

export function requestReceived(request: RequestReceived): void {
  tell("request", request.feed);
  if (request.path.startsWith("/every/")) {
    every(<i32>parseInt(request.path.substring(7)));
    return;
  }
  if (request.feed == null) return;
  const added: Proposed[] = [
    propose.feed(Element.category("everything")),
    propose.feed(Element.ttl(60), new When().only("rss")),
    propose.entry(Element.creator("Ada")),
    propose.entry(Element.category("a post"), new When().onKind("post")),
    propose.entry(Element.category("a page"), new When().onKind("page")),
    propose.entryText(TextPlace.Start, "<p>Hello</p>", new When().only("atom")),
    propose.entryText(TextPlace.End, "<p>Thank you, <a href=\"/about/\">all</a></p>"),
    propose.header("x-robots-tag", "noindex"),
  ];
  for (let index = 0; index < added.length; index++) {
    if (added[index] != Proposed.Taken) log.error("an addition is refused");
  }
  const refused = propose.entry(Element.itunesImage("http://example.com/a.png"));
  if (refused == Proposed.Address) {
    log.info(
      "the proposal is refused: it must lead to another address of the site, or in a feed begin with `/` or `https://`",
    );
  }
  if (request.query == "do=trap") throw new Error("told to");
}

export function responseAnswering(answer: ResponseAnswering): void {
  tell("answering", answer.feed);
}

export function responseSent(sent: ResponseSent): void {
  tell("sent", sent.feed);
}
