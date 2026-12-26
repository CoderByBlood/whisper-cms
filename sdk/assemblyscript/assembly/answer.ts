/** What a handler of a theme answers (specs/025-theme-runtime/contracts/host-interface.md). */

import { quoted } from "./text";

/** A reference to the host's own value at `path`, as JSON. */
export function reference(path: string): string {
  return "{\"$value\":" + quoted(path) + "}";
}

/**
 * `value` as JSON: text, a number, a boolean, or anything with `json(): string`, such as `Values`,
 * `Fields`, and what the host gave. A number that JSON does not have, such as `NaN`, is `null`.
 */
export function encoded<T>(value: T): string {
  if (isNullable<T>()) {
    if (changetype<usize>(value) == 0) return "null";
  }
  if (isString<T>()) return quoted(changetype<string>(value));
  if (isBoolean<T>()) return value ? "true" : "false";
  if (isInteger<T>()) return value.toString();
  if (isFloat<T>()) return isFinite(<f64>value) ? value.toString() : "null";
  // @ts-ignore: every other type that is accepted has it
  return value.json();
}

/** A list of values for a template. */
export class Values {
  /** Each value, as JSON. */
  private values: string[] = [];

  /** Adds `value`: text, a number, a boolean, `Values`, `Fields`, or what the host gave. */
  add<T>(value: T): Values {
    this.values.push(encoded<T>(value));
    return this;
  }

  /** The list as JSON. */
  json(): string {
    return "[" + this.values.join(",") + "]";
  }
}

/** Named values for a template. */
export class Fields {
  /** The names. */
  private names: string[] = [];
  /** The value of each name, as JSON. */
  private values: string[] = [];

  /** Sets `name` to `value`: text, a number, a boolean, `Values`, `Fields`, or what the host gave. */
  set<T>(name: string, value: T): Fields {
    return this.put(name, encoded<T>(value));
  }

  /** Sets `name` to the host's own value at `path`. */
  value(name: string, path: string): Fields {
    return this.put(name, reference(path));
  }

  /** Sets `name` to `json`, a value that is JSON already. Only the SDK uses it. */
  written(name: string, json: string): Fields {
    return this.put(name, json);
  }

  /** Sets `name` to the JSON `value`; the last one counts. */
  private put(name: string, value: string): Fields {
    const index = this.names.indexOf(name);
    if (index < 0) {
      this.names.push(name);
      this.values.push(value);
    } else {
      this.values[index] = value;
    }
    return this;
  }

  /** The values as JSON. */
  json(): string {
    let out = "{";
    for (let index = 0; index < this.names.length; index++) {
      if (index > 0) out += ",";
      out += quoted(this.names[index]) + ":" + this.values[index];
    }
    return out + "}";
  }
}

/**
 * What a handler answers: a page or a feed that is rendered from one of the theme's templates, or a
 * redirect. The host checks it, and a page that it refuses is the theme's failure. What a handler gives as text is
 * escaped wherever a template shows it.
 */
export class Answer {
  /** What is answered, as fields of JSON. */
  private fields: Fields = new Fields();
  /** What the template gets, if anything. */
  private context: Fields | null = null;
  /** Each header, as a pair of JSON. */
  private headers: string[] = [];

  /**
   * A page rendered from `template`, such as `post` for `templates/post.html`. Its status is 404 for
   * what was not found, and otherwise 200.
   */
  static page(template: string): Answer {
    const answer = new Answer();
    answer.fields.set("template", template);
    return answer;
  }

  /**
   * A page rendered from the most specific template of the theme that fits it: for the post `hello`,
   * `single-post-hello`, `single-post`, `single`, `singular`, or `index`. The guide to themes has the
   * whole hierarchy. The theme needs `whispercms.templates.hierarchy` in its `package.json`, and the
   * template `index`.
   */
  static hierarchy(): Answer {
    const answer = new Answer();
    answer.fields.set("hierarchy", true);
    return answer;
  }

  /**
   * A feed rendered from `template`, a template of XML such as `feed.xml` for `templates/feed.xml`. Only the
   * exported `feed`, and functions that `whispercms.routes` binds to routes such as `feed:rss` or
   * `feed:rss /podcast/`, answer with one.
   *
   * The host checks the feed before it sends it: each entry has an identity that the host gave, among
   * others. If anything is wrong, readers get the feed that WhisperCMS makes.
   */
  static feed(template: string): Answer {
    return Answer.page(template);
  }

  /** Another address of the site to ask at, such as `/projects/`, for now. */
  static redirect(address: string): Answer {
    const answer = new Answer();
    answer.fields.set("redirect", address);
    return answer;
  }

  /** The same redirect, for good. */
  permanent(): Answer {
    this.fields.set("permanent", true);
    return this;
  }

  /** The same page with `status`: 200 to 203, or 400 to 599. */
  status(status: i32): Answer {
    this.fields.set("status", status);
    return this;
  }

  /** The same page with the header `name`, one of those that a theme may set. */
  header(name: string, value: string): Answer {
    this.headers.push("[" + quoted(name) + "," + quoted(value) + "]");
    return this;
  }

  /**
   * The same page, whose template gets `value` as `name`: text, a number, a boolean, `Values`, `Fields`,
   * or what the host gave, such as an item or its body.
   */
  with<T>(name: string, value: T): Answer {
    this.given().set<T>(name, value);
    return this;
  }

  /**
   * The same page, whose template gets the host's own value at `path` as `name`: `found` is what was
   * found at the address, `found.item.body` its body, and `lookup.1` what the first lookup gave. A value
   * that is not there is missing in the template too.
   */
  value(name: string, path: string): Answer {
    this.given().value(name, path);
    return this;
  }

  /** What the template gets, begun when it was not. */
  private given(): Fields {
    let context = this.context;
    if (context == null) {
      context = new Fields();
      this.context = context;
    }
    return context;
  }

  /** The answer as the host takes it. */
  json(): string {
    let out = this.fields.json();
    out = out.substring(0, out.length - 1);
    const context = this.context;
    if (context != null) out += ",\"context\":" + context.json();
    if (this.headers.length > 0) out += ",\"headers\":[" + this.headers.join(",") + "]";
    return out + "}";
  }
}
