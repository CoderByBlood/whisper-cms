# Child themes

A child theme changes some parts of another theme, its *parent*, and leaves everything else to it: the footer, the colours, or the page of one category. It
has only the files that differ. When the parent gets a new version, your site has what is new in it, and your changes stay.

A child theme has no code, so you need nothing but `whisper`, `git`, and an SSH key.

## Change the default theme

This makes the theme `acme/harbour` for a site in `blog/repository` that is shown with [the default theme](default-theme.md). Use your own name instead of `acme`.

1. Make the project, outside of the site's repository:

   <!-- child: new -->
   ```sh
   whisper extension new harbour --id acme/harbour --parent whispercms/default
   ```

   Every page is still as before. `whisper theme parts harbour` lists what the parent has: each template, asset, and setting, with `inherited`,
   `overridden`, or `added`.

2. **The footer** is one small template. Take it over, and change it:

   <!-- child: take -->
   ```sh
   whisper theme take templates/parts/footer.html --project harbour
   ```

   `harbour/templates/parts/footer.html` is now your copy, and shown in the place of the parent's. For example:

   <!-- file: templates/parts/footer.html -->
   ```jinja
   <footer>
   <p>© {{ site.title }}. Come and see us at the harbour.</p>
   </footer>
   ```

3. **The colours** need no copy. The layout of the default theme has a place for what you add to the head of each page, the block `head`. Write
   `harbour/templates/layout.html`:

   <!-- file: templates/layout.html -->
   ```jinja
   {% extends "parent:layout" %}
   {% block head %}
   <link rel="stylesheet" href="{{ asset("harbour.css") }}">
   {% endblock %}
   ```

   `parent:layout` is the layout of the parent, though you now have a `layout` too. And `harbour/assets/harbour.css`, with the colour of links in light and in dark:

   <!-- file: assets/harbour.css -->
   ```css
   :root {
     --link: light-dark(#8a1538, #ff9db5);
   }
   ```

   The block `brand` is around the name of the site at the top of each page: put your logo there, as an `<img>` with the name as its `alt`.

4. **One category** can have a page of its own: `category-news.html` shows the category `news`. Write
   `harbour/templates/category-news.html`:

   <!-- file: templates/category-news.html -->
   ```jinja
   {% extends "parent:archive" %}
   {% block main %}
   <p class="banner">What is new at the harbour</p>
   {{ super() }}
   {% endblock %}
   ```

   `super()` is what the parent has in that block. [Which template shows a page](themes.md#which-template-shows-a-page) lists the names, and
   `whisper theme names /category/news/` tells for an address of your site which template is used, and which theme it is from.

5. Build it, and run its tests, which show a small site with it:

   <!-- child: build -->
   ```sh
   whisper extension build harbour
   whisper extension test harbour
   ```

6. Seal it, sign it with your key, and check it:

   <!-- child: seal -->
   ```sh
   whisper extension seal harbour/package
   ssh-keygen -Y sign -f ~/.ssh/id_ed25519 -n whispercms-extension harbour/package/files.sha256
   whisper extension validate harbour/package
   ```

7. Say in the site that you trust this key: `policy/acme.toml`, with the line in `~/.ssh/id_ed25519.pub`:

   ```toml
   schema = 1
   kind = "publishers"

   [publishers.acme]
   keys = ["ssh-ed25519 AAAA…"]
   ```

8. Install it, and choose it in `site.toml`:

   <!-- child: install -->
   ```sh
   whisper extension install harbour/package --site blog/repository
   ```

   <!-- child: site.toml -->
   ```toml
   [site]
   theme = "acme/harbour"
   ```

   The parent stays installed, as its code runs. Then `whisper validate`, commit, and start the server.

To go back, name `whispercms/default` again. Your content and settings are as they were.

To change something later, change the project, give it a higher `version` in `extension.toml`, repeat steps 5 and 6, and install it with `--replace`.

## What a child has

| Part | What counts |
| ---- | ----------- |
| `templates/` | A file of the same path takes the place of the parent's, wherever that is used: a partial applies in every page that includes it. Another path is a new template, also for the form of a [component](components.md#show-a-component-in-a-theme), `templates/components/<tag>.html`. |
| `assets/` | The same. The address of an asset changes when its content does, so no visitor sees an old one. |
| `[defaults]` in `extension.toml` | Other values for settings that the parent declares. What the site sets comes first. |
| `[settings]` | Settings of its own, for its templates: they are beside those of the parent in `settings`. It asks for `read-settings`. |
| `[templates.offers]` | Templates that authors can choose, beside those of the parent. |
| `[templates.locations]` | More [locations for menus](menus.md#show-menus-in-a-theme), beside those of the parent. |
| `[templates.regions]` | More [regions for widgets](widgets.md#show-widgets-in-a-theme), beside those of the parent. |
| `[accepts]` | What it accepts of plugins. What it does not say is as the parent says. |

Everything else is the parent's: which addresses the theme answers itself, the values that its templates get, and what it may do. A child cannot have code, routes, or
events, and its parent cannot have a parent. For that, [write a theme](themes.md#write-a-theme).

In a template of the child, `{% extends "parent:NAME" %}` and `{% include "parent:NAME" %}` use the parent's own template. Every other name is that of the
child's template, if there is one, and otherwise the parent's, also in the templates of the parent.

**Change as little as you can.** A file that you took over stays as it is, also when the parent repairs a mistake in its own. A block that you fill, or a small partial, leaves
you the rest. After a new version of the parent, look at what `whisper theme parts` calls `overridden`.

## When something does not fit

A child names the versions of its parent that it is for: `version = "^0.1.0"` is 0.1.0 and every later 0.1. `whisper validate` and `whisper extension install` check the two together.

| Problem | What to do |
| ------- | ---------- |
| `parent-not-installed` | Install the parent; for the default theme, `whisper theme add`. |
| `parent-version` | The parent has a version that the child is not for. Try the child with it (`whisper extension test --parent FOLDER`), and give it the new range. |
| `parent-refused` | The parent has a problem of its own, which is told too. |
| `parent-has-parent`, `parent-not-a-theme`, `own-parent` | Name another parent. |
| `template-missing`, `template-asset-missing`, `unknown-setting` | The parent no longer has what the child uses. |
| `case-differs` | Write the path as the parent does, with the same capitals. |
| `setting-taken` | Give your setting another name, or change the parent's with `[defaults]`. |
| `child-does-not-fit` | A new version of the parent was not installed, as your child would not work with it. Install a child that fits first, or delete the child. |

**If the two do not fit when a server starts**, it says so and shows the [built-in pages](themes.md#the-built-in-pages), so visitors can still read the site.

The commands for authors look for the parent in the folder that `--parent` names, then in the site that `--site` names or that this machine's settings do, then in `whisper`, which has the default theme. They say
which one they took.

## For authors of themes that others change

Somebody may have a child of your theme. Its templates, blocks, assets, and settings are then something that others build on. By the version that you give the next one, you tell them what
to expect: `^1.2` accepts every 1.x from 1.2, and `^0.1` every 0.1.x.

| Change | Version |
| ------ | ------- |
| A new template, block, asset, or setting; other text or colours; a repair | The next small one (1.2.1, or 1.3.0) |
| A template, partial, block, asset, or setting is gone or has another name | The next large one (2.0.0, or 0.2.0) |
| A template gets other values, or a setting another type or stricter rules | The next large one |

- Put what others are likely to change in small partials and blocks: the footer, the logo, a place in the `<head>`.
- Declare colours as custom properties of CSS, so that a child changes a few values.
- Leave the choice of templates to WhisperCMS (`hierarchy = true`), so that a child can add a page for one category.
- Use every template and asset by its name. A child's then takes its place by itself.

## If you know WordPress

| WordPress | WhisperCMS |
| --------- | ---------- |
| `Template: twentytwenty` in `style.css` | `[parent]` in `extension.toml`, with the versions that fit |
| A file of the same name replaces the parent's | The same, for assets and for every partial too |
| `functions.php` of the child runs before the parent's | A child has no code. Write a [plugin](extensions.md) for what a site does, whatever its theme |
| `wp_enqueue_style` for the parent's style | Nothing to do. The parent's style stays, and yours comes after it in the block `head` |
| `get_template_directory()` and `get_stylesheet_directory()` | `asset("name")` finds the file in the child, and otherwise in the parent |
| `get_template_part()` | `{% include "parts/name" %}`; the parent's own is `{% include "parent:parts/name" %}` |
| Missing parent: the theme is broken | `whisper validate` tells it before you commit, and a server shows the built-in pages |
| An update of the parent may break the child in use | The update is refused when you install it, before anything is written |
