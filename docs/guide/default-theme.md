# The default theme

A new site is shown with the theme `whispercms/default`. It has a page for everything a site can have: the latest posts or a
page of yours at the front, posts, pages, content of your own types, archives, the search, and what is not found. It works on
small and large screens, with a keyboard and a screen reader, in light and in dark. It loads nothing from other servers and
sets no cookies.

To change some of how it looks, such as the footer or the colours, make a [child theme](child-themes.md) of it: you write only what differs, without code, and
still get its new versions. To change most of it, make a theme of your own from it: [Write a theme](themes.md#write-a-theme).

## A new site

You need `whisper`, `git`, and an SSH key, which signs what you change (`ssh-keygen -t ed25519` makes one).

1. Create the site. `ana` is your name in it:

   <!-- new site: init -->
   ```sh
   whisper init blog --admin ana --signing-key ~/.ssh/id_ed25519.pub
   ```

   It says which files it wrote, where the settings of this machine are, and that it added the theme.

2. Have Git sign with the same key:

   ```sh
   cd blog/repository
   git config gpg.format ssh
   git config user.signingkey ~/.ssh/id_ed25519.pub
   ```

3. Write a post, `content/posts/hello.md`:

   <!-- new site: content/posts/hello.md -->
   ```markdown
   ---
   title: Hello
   author: ana
   status: published
   date: 2026-12-20T09:00:00Z
   ---
   The *first* post.
   ```

   The title of the site, its language, and its time zone are in `site.toml`.

4. Check it, and make the first commit:

   ```sh
   whisper validate
   git add site.toml policy extensions content
   git commit -S -m "Create site"
   ```

5. Say that this machine trusts this commit: write the id that `git rev-parse HEAD` prints into the settings file of the first step, as
   `trusted_commit = "…"`. Every later commit must be signed by somebody whom the site's policy permits to make it.

6. Start the server, and open <http://localhost:8080/>:

   ```sh
   whisper serve
   ```

Commit after each change. The running server takes it up within a minute.

## A site that you have already

In the working copy of the site:

<!-- site: add -->
```sh
whisper theme add
```

It adds what is missing of these, and says what each one means. Nothing changes for visitors until you commit it and start the server
with that commit.

| What | Where |
| ---- | ----- |
| The theme | `extensions/whispercms/default/` |
| Whose signature the site accepts for it | `policy/whispercms-publisher.toml` |
| What the theme may do | `policy/whispercms-grants.toml` |
| That it shows the site | `theme = "whispercms/default"` in `site.toml` |

If the site names another theme, that one stays, and the command says which line to change.

## A page at the front

The front page has the latest posts. To have a page of yours there, and the posts somewhere else, name both in `site.toml`:

<!-- front page: site.toml -->
```toml
[front_page]
page = "about"
posts = "news"
```

`content/pages/about.md` is then at the address of the site, and the latest posts are at `/news/`, below the title and the text of
`content/pages/news.md`. [Configuration](configuration.md#the-front-page) has the details.

A page that says all in its own text, without a visible heading, an author, or a date, asks for the template `landing`. Its gallery, its files to download, and
links to the pages above and below it are still shown, if it has any:

<!-- front page: content/pages/about.md -->
```markdown
---
title: About us
author: ana
status: published
template: landing
---
## We build boats

Come and see them.
```

## What the pages have

- **Every page**: the [menus](menus.md) that you choose for the locations `primary`, in the header, and `footer`, at the end; the search and the feeds, unless the site turns them [off](configuration.md#search), the switch between light and dark, and, at the end,
  links to each listing and to the first 20 pages that are below no other. A menu for `footer` takes the place of these links.
- **Beside the content of every page**: the [widgets](widgets.md) that you place in the region `sidebar`. On a small screen they come after the content. There is nothing without them, and on a page
  with the template `landing`.
- **A post**: its author, date, picture, gallery, files to download, categories, tags, and other terms, and the posts before and after it.
- **A page**: the pages above it, and those directly below it, also with the template `landing`.
- **A list**: its items, and links to its first, previous, next, and last page.

The theme's own words are English. On a site in another language they say so, so that a screen reader pronounces them well. To translate them,
make a [child theme](child-themes.md) with a `templates/parts/words.html` of its own: they are all there.

## A new version

A new version of `whisper` may have a new version of the theme. Your site keeps the one in its repository until you run
`whisper theme add` again, look at the change with `git diff`, and commit it. The command refuses to replace files that somebody changed, and
never goes back to an older version. Do not change the theme's own files: put what differs in a [child theme](child-themes.md). A child that would not work with the
new version is named, and then nothing is written.

## Whom the site trusts, and how to take it back

The theme is an extension like any other. Its files are signed with the key of the WhisperCMS project, whose public half is in
`policy/whispercms-publisher.toml`. By your commit the site accepts what is signed with that key, **if it is in your repository**.
Nobody can put it there without a signature of somebody whom your policy permits: neither `whisper` nor the project ever writes to your site by itself.

The theme can look up what visitors may see, for the links at the end of each page and those around a post, and it can write to
the log. It can change nothing, and reach no other server. Without `read-content` in `policy/whispercms-grants.toml`, the pages are whole, but for these links.

**To take it back**, delete the line `theme` in `site.toml`, both files in `policy/`, and the folder `extensions/whispercms/default/`. The site is then
shown with the [built-in pages](themes.md#the-built-in-pages), until you choose another theme. For a new site without any of it, use
`whisper init --no-theme`.

**If the project's key is ever lost or stolen**, the [change log](../changelog.md) says so, and gives the new one. Then:

1. Look at `git log -- extensions/whispercms`: every change there should be one that you made.
2. Update `whisper`, and delete `policy/whispercms-publisher.toml` and `extensions/whispercms/default/`.
3. Run `whisper theme add`, which writes the new key and a theme signed with it, and commit.

The command never replaces a key by itself: on a site that trusts another one for `whispercms`, it writes nothing, and says so.

## Accessibility

The theme is made for [WCAG 2.2](https://www.w3.org/TR/WCAG22/), level AA. With every change, a browser opens every page of two test sites on a small and on a large screen, in
light and in dark, and the checker [axe-core](https://github.com/dequelabs/axe-core) looks for problems. A machine finds only some of them, so people check these by hand:

| What | Who, when, and with what |
| ---- | ------------------------ |
| Every link, button, and field is reached and used with the keyboard alone, in the order of the page, and is seen to be chosen | not yet |
| A screen reader reads each kind of page in order, and its lists of headings, links, and regions make sense | not yet |
| At a zoom of 400 % nothing is cut off, and nothing needs scrolling to the side | not yet |
| With more contrast chosen on the device, the pages follow, and nothing moves by itself | not yet |
| After a search, and on a page that is not found, it is clear what happened and how to go on | not yet |

What you write counts too: give pictures a text that says what they show, start the headings in a text at the second level, and let the words of a link say where it leads.
