# {{name}}

The WhisperCMS theme `{{id}}`. It shows every kind of page of a site, in a light and a dark mode.

- `src/lib.rs` has one handler for every kind of page. It gives the values, and WhisperCMS chooses the template.
- `templates/` has the pages, each named after what it shows: add `category-news.html`, and the category `news` looks as you
  write it, without a change of code. `templates/layout.html` is what is around each, and `templates/parts/words.html` has
  every word of the theme's own.
- `templates/landing.html` is offered to authors: a page with `template = "landing"` is shown with it.
- `templates/layout.html` has the blocks `head`, for a style or a script, and `brand`, for a logo. Others can change parts of
  this theme with a child theme, which needs no code: `whisper extension new my-theme --id you/my-theme --parent FOLDER`.
- `discovery.head` in `templates/layout.html` writes what search engines and browsers need in the head: the page's canonical address, and the site's icon.
- `assets/` has the style and the script of the modes. The device decides between light and dark, until
  the visitor presses the button; the browser keeps that choice, without a cookie.
- `tests/pages.toml` asks for every kind of page of the small site in `tests/site`, and `tests/front-page.toml`,
  `tests/menus.toml`, and `tests/widgets.toml` for sites with a front page of their own, menus, and widgets.

You need Rust with the target `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`)
and `whisper`.

1. Build it into the folder `package`:

   ```sh
   whisper extension build
   ```

2. Test it as a server would run it, with the test files in `tests/`, and with the tests in Rust:

   ```sh
   whisper extension test
   cargo test
   ```

3. Seal the package, and sign it with your key as the line it shows says:

   ```sh
   whisper extension seal package
   ssh-keygen -Y sign -f ~/.ssh/your-key -n whispercms-extension package/files.sha256
   ```

4. Check it as every site will, and install it in a site:

   ```sh
   whisper extension validate package
   whisper extension install package --site path/to/site
   ```

   The install lists what the theme requests, and the lines that grant it.

5. Choose it in the `site.toml` of that site. A site is shown with one theme:

   ```toml
   [site]
   theme = "{{id}}"
   ```
