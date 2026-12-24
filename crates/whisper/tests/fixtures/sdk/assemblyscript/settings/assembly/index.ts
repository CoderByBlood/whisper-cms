// Has a setting of every type, and logs the value of each.

import { RequestReceived, log } from "@whispercms/sdk";
import { Rate, Settings, Shops } from "./settings";

function text(value: string | null): string {
  return value == null ? "none" : value;
}

function texts(values: string[] | null): string {
  return values == null ? "none" : values.join(",");
}

function integers(values: i64[] | null): string {
  return values == null ? "none" : values.join(",");
}

function decimals(values: f64[] | null): string {
  return values == null ? "none" : values.join(",");
}

function booleans(values: bool[] | null): string {
  return values == null ? "none" : values.join(",");
}

function rate(rate: Rate): string {
  return [
    rate.country,
    rate.price.toString(),
    rate.hasFreeAbove ? rate.freeAbove.toString() : "none",
    rate.hasExpress ? rate.express.toString() : "none",
    integers(rate.zones),
    text(rate.type),
  ].join("/");
}

function shops(shops: Shops[] | null): string {
  return shops == null ? "none" : shops.map<string>((shop: Shops): string => text(shop.name)).join(";");
}

function say(name: string, value: string): void {
  log.info(name + "=" + value);
}

export function requestReceived(request: RequestReceived): void {
  const settings = Settings.read();
  if (settings == null) {
    log.warning("denied");
    return;
  }
  say("currency", settings.currency);
  say("days", settings.days.toString());
  say("share", settings.hasShareOfAll ? settings.shareOfAll.toString() : "none");
  say("loud", settings.hasLoud ? settings.loud.toString() : "none");
  say("title", text(settings.title));
  say("footer", settings.footer);
  say("tags", texts(settings.tags));
  say("sizes", integers(settings.sizes));
  say("ratios", decimals(settings.ratios));
  say("answers", booleans(settings.answers));
  say("since", settings.since);
  say("accent", settings.accent);
  say("terms", text(settings.terms));
  say("logo", text(settings.logo));
  say("rates", settings.rates.map<string>((one: Rate): string => rate(one)).join(";"));
  say("shops", shops(settings.shops));
}
