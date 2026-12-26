# {{name}}

The WhisperCMS theme `{{id}}`, a child of `{{parent}}`: it shows a site as its parent does, but for the files that it has
itself. It has no code, so `whisper` is all you need.

1. See what the parent has. Each template, asset, and setting is `inherited` until you have one of the same name:

   ```sh
   whisper theme parts
   ```

2. Take over a file that you want to change, one that the list names, and edit it. Everything else stays the parent's, also when
   that gets a new version:

   ```sh
   whisper theme take templates/index.html
   ```

   A template of another name is new: `templates/category-news.html` shows the category `news`, if the parent leaves the choice
   of its templates to WhisperCMS.

3. Build it into the folder `package`, and test it with the site in `tests/site`:

   ```sh
   whisper extension build
   whisper extension test
   ```

   These commands find the parent in the site that your settings name, or in the one that you name with `--site`, or else in `whisper` if it is
   the default theme. `--parent path/to/package` names another.

4. Seal the package, and sign it with your key as the line it shows says:

   ```sh
   whisper extension seal package
   ssh-keygen -Y sign -f ~/.ssh/your-key -n whispercms-extension package/files.sha256
   ```

5. Check it as every site will, and install it in a site that has the parent:

   ```sh
   whisper extension validate package
   whisper extension install package --site path/to/site
   ```

6. Choose it in the `site.toml` of that site. The parent stays installed, as its code runs:

   ```toml
   [site]
   theme = "{{id}}"
   ```
