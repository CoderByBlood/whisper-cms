# {{name}}

The WhisperCMS plugin `{{id}}`. It logs the path of each request, and has a component for content,
`<{{package}}-notice>`, which shows a notice.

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

   The install lists what the plugin requests, and the lines that grant it.
