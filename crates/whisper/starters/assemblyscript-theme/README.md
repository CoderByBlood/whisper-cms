# {{name}}

The WhisperCMS theme `{{id}}`. It shows every kind of page of a site, in a light and a dark mode.

- `assembly/index.ts` has a handler for each kind of page. It chooses the template and its values.
- `templates/` has the pages, and `templates/layout.html` what is around each.
- `assets/` has the style and the script of the modes. The device decides between light and dark, until
  the visitor presses the button; the browser keeps that choice, without a cookie.
- `tests/pages.toml` asks for every kind of page of the small site in `tests/site`.

You need Node.js and `whisper`. Install the compiler and the SDK once:

```sh
npm install
```

1. Build it into the folder `package`:

   ```sh
   whisper extension build
   ```

2. Test it as a server would run it, with the test files in `tests/`:

   ```sh
   whisper extension test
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
