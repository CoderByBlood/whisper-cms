# {{name}}

The WhisperCMS plugin `{{id}}`. It provides media: a site can show pictures, sounds, videos, and documents that
are kept with a service, by their names. Nothing is copied, and visitors load them from the service.

You need Rust with the target `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`)
and `whisper`.

1. Change the addresses, the widths, and the values in `Cargo.toml` to those of the service, and the
   tests in `tests/` with them.

2. Build it into the folder `package`, and test it. No service is asked:

   ```sh
   whisper extension build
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

   The install lists what the plugin requests, and the lines that grant it.

5. In the site's `site.toml`, give the service a name of the site's own choice, and the values:

   ```toml
   [library.photos]
   plugin = "{{id}}"
   values = { account = "regatta" }
   ```

   Authors then write `![The start](library:photos/2026/start.jpg)`.
