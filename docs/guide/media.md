# Media

Photos, sounds, videos, and other files come from one of two places:

| Where the file is | You write | Visitors load it from |
| ----------------- | --------- | --------------------- |
| In the site's repository, in the folder `media/` | the path of the file | your site |
| With a service that keeps your media, such as a photo service | `library:`, a name that you chose, and the name of the file there | the service |

The folder always works, and needs no plugin. For a service, you install the plugin that knows its addresses, and give the service a
name in `site.toml`: it is then a **library** of your site. A third way, an `https://` address, leads to any other file on the web.

## Pictures in the text

<!-- media: body -->
```md
![A bowl of soup](../../../media/2026/soup.jpg)

![The start of the race](library:photos/2026/start.jpg)
```

The first is the path from the file that you write in, as for [every link](content.md#links-and-images). The second is the same wherever
you write it. Each picture needs [a text](content.md#pictures-need-a-text), or has to say that it tells a reader nothing.

A link can lead to any file, a sound or a document as well: `[Listen to the talk](library:sounds/2026/talk.mp3)`.

In the part before the name, write a space as `%20`, `%` as `%25`, `#` as `%23`, and `?` as `%3F`.

## The picture of an item, its gallery, and its attachments

They stand in the [front matter](content.md) of a post or page, where paths begin in `media/`:

<!-- media: item -->
```toml
+++
title = "The regatta"
featured_image = { file = "library:photos/2026/start.jpg", alt = "Twelve boats at the start" }
gallery = [
  { file = "2026/buoy.jpg", alt = "A boat rounds the first buoy", caption = "The first round" },
  { file = "library:photos/2026/finish.jpg", alt = "Two boats at the finish" },
]
author = "ana"
status = "published"
attachments = [
  { file = "2026/results.pdf", name = "All results" },
  { file = "library:sounds/2026/interview.mp3", name = "The winners, in their own words" },
]
+++
```

| Key | Meaning |
| --- | ------- |
| `file` | The medium. It is all that a file without any of the others needs: `"2026/results.pdf"`. |
| `alt` | What a picture shows, at most 1,000 characters. |
| `decorative` | `true` for a picture that tells a reader nothing. Not together with `alt`. |
| `caption` | A text that is shown with a picture. |
| `name` | What an attachment is called, instead of the name of its file. |
| `width`, `height` | The size of a picture that is not in `media/`, in pixels; both or neither. The text around it then stays in its place while the picture loads. |

A gallery has at most 200 pictures, and an item at most 50 attachments. The featured image and the gallery take pictures only. The
theme decides [where it shows them](#media-in-a-theme).

**Everything in `media/` is public**, also a file that only a draft uses: whoever knows its address gets it. Keep what nobody may see yet out of the repository.

## Media with a service

1. Install the plugin for your service, and commit it.
2. Grant it what it asks for in the [policy](policy.md#grants-file). `whisper extension install` shows the lines:

   <!-- media: grant -->
   ```toml
   [grants."acme/photocloud"]
   capabilities = ["serve-media"]
   media = ["regatta.photocloud.example"]
   ```

3. Name the library in [`site.toml`](configuration.md#libraries):

   <!-- media: library -->
   ```toml
   [library.photos]
   plugin = "acme/photocloud"
   values = { account = "regatta" }
   ```

4. Write `library:photos/` and the name that the file has with the service. [`whisper library list`](usage.md#whisper-library-list---site-repository---format-humanjson) shows whether
   the library can be used, and where your content uses it.

**The service sees your visitors.** Their browsers load the media from its hosts, which so learn the network address of each visitor, and often the
page. That is what you allow with `serve-media`, and only for the hosts in `media`.

WhisperCMS itself never calls the service. It does not add files there, does not copy them, and does not check that they are there: a name that the
service does not have is a picture that does not load, and no check can find that. Add files and change what the service knows of them with the service's own tools.

If a library cannot be used, because its plugin is missing or refused, the policy does not grant it, or a value is missing, visitors go on to get the
site: pictures are shown as their texts, and links as their words. `whisper validate` says why, and which items use it. When the library can be used
again, everything is shown again, without a change of any item. If the plugin is in [quarantine](extensions.md), nothing changes, as none of its code
runs for an address.

To change to another service, change `plugin` and `values`. The items stay as they are, if the files have the same names there.

### Smaller pictures for small screens

A service can offer each picture in several widths. Pages then name them all, and each browser loads the one that fits its screen. You do not have
to do anything for that.

The files in `media/` are always sent as they are. If your plugin can also make smaller forms of pictures that are elsewhere, it can do so for those:

<!-- media: variants -->
```toml
[media]
variants = "photos"
```

The service then loads each picture from your site, so this works only for a site that it can reach.

## Media in a theme

An item has `item.picture`, its featured image, and `item.media` with its declared fields of the type `media`, such as `item.media.photo`. On its own page it also has
`item.gallery` and `item.attachments`. Each of these is a medium, or a list of them:

| Of a medium | What it is |
| ----------- | ---------- |
| `address` | where visitors load it from; missing if its library cannot be used |
| `alt` | what a picture shows; empty if it is decorative |
| `decorative` | whether it tells a reader nothing |
| `caption` | the text to show with it, if it has one |
| `name` | what to call it: the name that the author gave, or that of its file |
| `type` | its media type, such as `image/jpeg`, if its name tells |
| `size` | its size in bytes, if it is in `media/` |
| `width`, `height` | the size of a picture in pixels, if it is known |
| `variants` | the addresses of a picture in other widths, each with its `width` and `address`, if there are any |

The filter `picture` writes the whole `<img>`, with the text, the size, and every width. Do not write one by hand: the text is easily left out.

<!-- media: template -->
```html
{% if item.gallery %}
<ul>
  {% for one in item.gallery %}
  <li>{{ one|picture(sizes="(min-width: 42rem) 20rem, 100vw", loading="lazy") }}{% if one.caption %} {{ one.caption }}{% endif %}</li>
  {% endfor %}
</ul>
{% endif %}
{% if item.attachments %}
<ul>
  {% for one in item.attachments %}
  <li><a href="{{ one.address }}">{{ one.name }}</a>{% if one.size %} ({{ one.size|file_size }}){% endif %}</li>
  {% endfor %}
</ul>
{% endif %}
```

`sizes` tells browsers how wide the picture is on the page, so that they load a fitting one. It is what
[HTML](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/img#sizes) says. Without it, a browser takes the picture to be as wide as the window.

`whisper validate` gives the notice `media-not-shown` for items with a gallery or attachments, if no template of the theme names them.

## Write a provider

A plugin provides media with a declaration. No code runs for an address. Begin with a project that has one:

<!-- media: new -->
```sh
whisper extension new photocloud --id acme/photocloud --language rust --media
```

| Language | Where |
| -------- | ----- |
| Rust | `[package.metadata.whispercms.media]` in `Cargo.toml` |
| AssemblyScript | `whispercms.media` in `package.json` |

<!-- media: provider -->
```toml
[package.metadata.whispercms.media]
description = "Pictures that you keep at PhotoCloud"
address = "https://{account}.photocloud.example/{name}"

[package.metadata.whispercms.media.variants]
widths = [480, 960, 1920]
address = "https://{account}.photocloud.example/w{width}/{name}"

[package.metadata.whispercms.media.local]
address = "https://{account}.photocloud.example/fetch/w{width}/{address}"

[package.metadata.whispercms.media.values.account]
description = "The name of your account"
```

What stands in braces is put in by WhisperCMS:

| In braces | What it is |
| --------- | ---------- |
| `{name}` | The name of the medium. The `/` in it stay, and anything else that has a meaning in an address is escaped. |
| `{width}` | One of the widths. |
| `{address}` | The whole address of a picture of the site, escaped as one part. |
| Any other | One of your values, which each site gives in `site.toml`. |

- An address begins with `https://`, and has no user, no port, and no part after `#`. Its host can have values in it, and nothing else in braces.
- A value has 1 to 128 letters, digits, `.`, `_`, and `-`.
- `extension build` checks the declaration, writes it into the [manifest](extensions.md#media-with-a-service), and requests `serve-media`.
- An address is the same for everybody, and never runs out: a service whose addresses need a signature cannot be used in this way.

Test it without the service. A [test](extensions.md#test) with `library` shows Markdown on a site that has a library `test` of the plugin, with these values:

<!-- media: test -->
```toml
format = 1

[[test]]
name = "links to a document"
library = { account = "regatta" }
component = "[The results](library:test/2026/results.pdf)"
expect = { html = '<p><a href="https://regatta.photocloud.example/2026/results.pdf">The results</a></p>' }
```

A plugin provides one kind of address. A site can name it for several libraries, with other values for each.

## If you know WordPress

| In WordPress | Here |
| ------------ | ---- |
| Media Library | the folder `media/` of the repository, or the service that keeps your media |
| Add New Media File | commit the file, or add it with the service's own tools |
| Alternative Text of a file, for every use of it | `alt` where the picture is used, as it can tell something else in each place; required, or `decorative` |
| Set featured image | `featured_image` |
| Gallery block | `gallery` in the front matter |
| File block | `attachments`, or a link |
| `the_post_thumbnail()` | `{{ item.picture|picture }}` |
| `add_image_size()`, and the smaller files made at each upload | the widths of a service; files in `media/` are sent as they are |
| A plugin that moves uploads to a service | a plugin that provides media, and `library:` |
