# HTTPS

Whoever opens your site must get it as you wrote it, and nobody on the way may read or change what they
exchange. So `whisper serve` encrypts by itself, and does not start when its settings would let other
machines ask for the site in plain text. No setting turns that off.

There are four ways to serve a site. Choose one:

| Way | For | What to set |
| --- | --- | ----------- |
| This machine only | writing, and trying things out | nothing: it is the default |
| [An automatic certificate](#an-automatic-certificate) | a site on the internet | the server obtains and renews it |
| [Your own certificate](#your-own-certificate) | an intranet, or a certificate that you get elsewhere | its files |
| [Behind a proxy](#behind-a-proxy) | a server that shares its address with other services | `behind_proxy` |

All settings here are [local instance settings](configuration.md#local-instance-settings), but for
`site.base_address`, which is in `site.toml`. `whisper validate` says what is wrong with them.

## An automatic certificate

The server asks [Let's Encrypt](https://letsencrypt.org/), free of charge, for a certificate, and renews
it when a third of its life is left or when Let's Encrypt advises to.

1. Let the host name of your site lead to the server: its DNS entry (`A`, and `AAAA` if the server has an
   IPv6 address) names the server's address. If the address is wrong, or an old `AAAA` is left over, no
   certificate is given.
2. Let the internet reach the ports 443 and 80 of the server, in its firewall and its router.
3. In `site.toml`, set the address that visitors will use, and commit it:

   ```toml
   [site]
   base_address = "https://example.com/"
   ```

4. Read the [terms of Let's Encrypt](https://letsencrypt.org/repository/), and accept them in the instance
   settings. An e-mail address is optional:

   ```toml
   [server]
   listen = "0.0.0.0:443"
   additional_hosts = ["www.example.com"]

   [server.automatic_certificate]
   accept_terms = true
   contact = "admin@example.com"
   ```

   With an IPv6 address, write `listen = "[::]:443"`. Leave `additional_hosts` out if there are none; each
   of them must lead to the server as well.
5. The server keeps the certificate and its key in the [secrets store](secrets.md#the-certificate-that-the-server-obtains).
   The first start makes the key of that store in a file, and the log says where: back it up.
6. Start the server:

   ```text
   $ whisper serve
   …
   waiting     for a certificate from https://acme-v02.api.letsencrypt.org/directory
   certificate example.com, www.example.com, by C=US, O=Let's Encrypt, CN=E7, until 2027-03-19T01:02:16Z
   search engines  may list this site
   serving     https://example.com/  fingerprint sha256:4be1…
   ```

The first certificate usually takes less than a minute, and until then nothing is served. If it fails, the log
says why and when the server asks next: after some minutes at first, and then at the latest after an hour, as
authorities refuse those who ask too often. Correct the cause and wait, rather than starting the server again and
again: it remembers when it may ask. Later starts use the stored certificate and ask nobody.

Every certificate is entered in public lists, so anyone can learn its host names. Don't name a host that
should stay unknown.

To try this without the limits of the real service, use its test service, whose certificates browsers
do not trust:

```toml
[server.automatic_certificate]
accept_terms = true
authority = "https://acme-staging-v02.api.letsencrypt.org/directory"
```

Any other authority that speaks ACME can be named as well. One of your own network may need
`authority_root`, a PEM file with the root certificate that the server trusts for it.

### Through a proxy

If the server reaches the internet only through a proxy, it asks the authority through that one as well: [a proxy on the way
out](usage.md#a-proxy-on-the-way-out) says how to name it. Two things stay as they are:

- The authority checks your host names by connecting to them, from the internet. That does not go through the proxy, so the ports 443 and 80 must be
  reachable as above.
- An authority of your own network is asked through the proxy too, unless its host is in `outbound.direct`, or in `NO_PROXY` if a variable names the
  proxy.

When the proxy does not lead to the authority, the log says that it is the proxy, and the server tries again as it does when the authority cannot be reached.

## Your own certificate

Name the files of the certificate and its key, both in PEM:

```toml
[server]
listen = "0.0.0.0:443"

[server.certificate]
chain = "tls/fullchain.pem"
key = "tls/privkey.pem"
```

- The `chain` file holds the certificate first, and after it those that lead to its authority. A missing one
  is the most common mistake: some browsers show the site, and others refuse.
- Only the owner may read the key file: `chmod 600 tls/privkey.pem`. Otherwise the server does not start. On
  Windows this is not checked; give the file to the account that runs the server, and to nobody else.
- The certificate must cover the host of `site.base_address` and every one of `additional_hosts`, and be
  valid now. It may be signed by an authority of your own.
- To move the site to another host, first replace the certificate by one for both names, and then change
  `site.base_address`. While the certificate in use lacks the new host, the change
  [is not in force](live-content.md#why-is-my-post-not-there). With an automatic certificate, start the server
  again once DNS leads the new host to it: the start obtains a certificate for it.

Replace the files when the certificate is renewed. The server looks at them every 30 seconds and uses the new
ones without a restart; nobody's connection is cut. Files that it cannot use change nothing, and the log says
why. From a third of the certificate's life before its end, the log warns once a day, and in the last seven days
it reports an error. [Metrics](../contributing/observability.md#metric-catalogue) tell the time left.

## Behind a proxy

A proxy in front of the server can encrypt for visitors instead, such as Caddy, nginx, or a load
balancer. Then the server speaks plain HTTP, to the proxy only.

**On the same machine**, leave `server.listen` as it is. Nothing else can reach the server.

**On another machine**, say that the proxy encrypts, and name it:

```toml
[server]
listen = "10.0.0.2:8080"
behind_proxy = true
trusted_proxies = ["10.0.0.5"]
```

The server answers only the machines in `trusted_proxies`, and itself; it closes every other connection. What you
take on, as the server cannot see it:

- The proxy encrypts for visitors, renews its certificate, and sends those who come by plain HTTP to HTTPS.
- Nobody else can read or change what the proxy and the server exchange, which is **not encrypted**. Use a
  network of your own, and never the internet.
- The proxy passes on the path as the visitor sent it, and says who the visitor is, as
  [limits for visitors](usage.md#behind-a-proxy) need.

`site.base_address` is the `https://` address that visitors use.

## What visitors get

- TLS 1.3 and 1.2, with the methods that have no known weakness. Programs that know neither cannot connect; every
  browser since 2014 can.
- HTTP/2, and HTTP/1.1 for programs that do not speak it.
- `Strict-Transport-Security` for a year with every answer, when the base address is `https://`: a browser that has
  seen the site once will not use plain HTTP for it again. **Don't go back to `http://`** after others have
  visited, as their browsers would refuse it.
- Over plain HTTP, on port 80, only the way to the same address over HTTPS. `http_listen = "off"` closes it.
- Only the site's own hosts. Additional hosts lead to the base address, any other name is refused.

## Ports below 1024

On Linux, programs of ordinary users may not listen on the ports 80 and 443. Don't run the server as `root`:
permit it these ports. With systemd, in the service's file:

```text
[Service]
User=whisper
AmbientCapabilities=CAP_NET_BIND_SERVICE
NoNewPrivileges=yes
```

Or give the program the right, again after every update: `sudo setcap cap_net_bind_service=+ep /usr/local/bin/whisper`.

In a container, let the server listen on ports above 1023 and publish them as 443 and 80. As the server then cannot
tell that 80 is meant, name both: `listen = "0.0.0.0:8443"` and `http_listen = "0.0.0.0:8080"`. macOS and
Windows have no such limit.

## When it does not start

With `--format json`, `reason` is the name in the first column.

| Reason | What to do |
| ------ | ---------- |
| `unencrypted` | Choose one of the four ways above. |
| `base_address_insecure` | Write `site.base_address` with `https://`. |
| `proxy_and_certificate` | Remove `behind_proxy` or the certificate: only one can encrypt. |
| `host_not_nameable` | No authority gives a certificate for an IP address or a name without a dot: use a public name, or your own certificate. |
| `no_effect` | Remove the setting: it does nothing without a certificate. |
| `same_port` | Give `http_listen` another port than `listen`. |
| `host_twice` | Remove the host of the base address from `additional_hosts`. |
| `certificate_unreadable` | The files are not there, not PEM, or too large. |
| `certificate_key` | The key belongs to another certificate. |
| `certificate_names` | Get a certificate that covers the host it names. |
| `certificate_time` | The certificate has ended or is not valid yet. If it should be, check the machine's clock. |
| `key_file_exposed` | Run `chmod 600` on the key file. |
| `secrets` | The [secrets store](secrets.md) cannot be opened, so nothing could be kept in it. |
