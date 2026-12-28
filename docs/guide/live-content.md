# Live content

A running server shows new content without a restart. It looks at its own copy of the repository once a minute, checks what
is new there as [`whisper pull`](usage.md#whisper-pull---environment-name---format-humanjson) does, and serves it. Visitors notice nothing but the new content: no request is refused, and
each page is wholly from before or wholly from after.

It never asks the remote by itself, but for once after its start, to say in the log whether it is behind. So new commits must come to the machine in one of two ways:

- **By hand**, or by a job of yours: `whisper pull` in the site's folder. A plain `git pull` in `<site directory>/repository` works too. The change is there within a minute.
- **By a notice**: the host of your repository [tells the server](#tell-the-server-of-new-commits) of each push, and the change is there within seconds.

**What you push is public within seconds**, or within a minute, once it is pulled. Keep what is not finished a `draft`, or on a branch that is not that of an environment.

## What needs a restart

| A commit that changes | What happens |
| --------------------- | ------------ |
| `content/`, `media/`, or anything else that is not named below | It is served without a restart. |
| `site.toml`, `policy/`, `extensions/`, or `settings/` | It waits, and everything after it too, until you restart the server. |

- The names and other data of authors are in `policy/identities.toml`, so a change of an author waits for a restart as well.
- A commit that changes both waits as a whole, and so does content that is pushed later. Nothing is ever served in part.
- If a later commit takes the change of the configuration back, the server goes on by itself.
- The [settings of the machine](configuration.md#local-instance-settings) and [secrets](secrets.md) are read at the start. Only the token of the Git remote is read each time the remote asks for it.

A restart serves the newest verified commit that the machine has. It does not pull: only the very first start gets the repository from the remote. To
go to the newest state of the remote, run `whisper pull` and then restart.

## Tell the server of new commits

GitHub, GitLab, and Forgejo can send a message, a *webhook*, after each push. The server takes such notices only if you set it up for them, and only from a sender who proves to know a secret that
you chose. A notice makes the server fetch from its own remote, and nothing else: what the notice says is not even read, and each commit is verified as always.

1. In the [settings of the machine](configuration.md#local-instance-settings), say who sends them. The site needs a `repository` to fetch from.

   <!-- live: both settings.toml -->
   ```toml
   [server.notices]
   from = "github"
   ```

   The other values are `"gitlab"` and `"forgejo"`.
2. Make a secret, and store it. It has at least 32 visible characters without spaces, 10 of them different; `openssl rand -hex 32` makes a good one:

   ```sh
   whisper secret set repository.notice --environment production
   ```

3. Start the server again. It says where it takes notices:

   ```text
   notices     from github, at https://example.com/_whisper/repository/notice
   ```

4. Give that address and the secret to the host of the repository:

   | Host | Where | What to enter |
   | ---- | ----- | ------------- |
   | GitHub | the repository's *Settings*, *Webhooks*, *Add webhook* | the address as *Payload URL*, the secret as *Secret*, and only pushes as the event. The *Content type* does not matter |
   | GitLab | the project's *Settings*, *Webhooks*, *Add new webhook* | the address as *URL*, and pushes as the *Trigger*. *Generate signing token* shows a token that begins with `whsec_`, and shows it only once: store that in step 2. The older *Secret token* works too, but it is sent along with each notice |
   | Forgejo | the repository's *Settings*, *Webhooks*, and there a new one for Forgejo | the address as *Target URL*, the secret as *Secret*, and *Push Events* as what it is triggered on |

5. Send a test from there, or push something. The log says `a notice of new commits was taken`, and then `the remote was fetched after a notice`.

**Let notices come over an encrypted connection only**, so to an address that begins with `https://`. A server with a [certificate](https.md) takes them in no other way. Behind a [proxy](usage.md#behind-a-proxy) the
proxy must encrypt, and must pass on the path, the headers, and the message as they are. If the server cannot be reached from the internet, a host on the internet cannot tell it anything: let a job of yours run `whisper pull` instead.

What the sender is answered:

| Answer | Why |
| ------ | --- |
| 202 | The notice was taken. This does not say whether there was anything new. |
| 401 | It is not proven: the secret at the host is not the one that the server has, or `from` names another host. |
| 404 | The server is not set up for notices, or was not started again since. |
| 408, 413 | It took longer than 30 seconds, or is larger than 25 MB. |
| 429, 503 | There were too many at once. |

After a notice the server fetches at once, but not more often than every 5 seconds; many notices lead to one fetch. A fetch that takes longer than 10 minutes, or in which an `https://` remote says nothing for 30 seconds, is given up. After a failure the server tries
again, six times at most: after 1, 2, 4, 8, 16, and 32 minutes. Then it waits for the next notice.

## Why is my post not there?

Look for the newest of these lines in the log of the server. Each comes once, and again after a day if nothing changed.

| The log says | What to do |
| ------------ | ---------- |
| `a commit was taken up` | Nothing: it is served. If a post is not there, it is a draft, or its date has not come. `whisper content list` says which. |
| `a commit changes the configuration, and waits for a restart, with all that is new` | Restart the server. `changed` says what is different. |
| `the content of a commit is invalid, and is not served` | The lines `a problem of the content` after it say where, and what is wrong. Correct that in a new commit. `whisper validate` shows the same before you push. |
| ``there are more problems; `whisper validate` shows them`` | The log has the first 20. Run `whisper validate` for all. |
| `a commit was refused` | `reason` says why: most often it is not signed, or its signer may not change what it changes ([Policy](policy.md#signers-file)). Take it out of the branch, and push the work again, signed by somebody who may. |
| `the branch is behind what is served, which stays as it is` | Somebody moved the branch back. To take content back, push a commit that undoes the change (`git revert`). |
| `the history of the branch was rewritten; what is served stays as it is, until a restart` | Avoid a forced push. To serve the new history, restart the server; `whisper pull` says whether it accepts it. |
| `the branch is gone; what is served stays as it is` | Push the branch of the environment again, or remove the environment from `site.toml`. |
| `a branch of the remote cannot be followed, and stays as it is here` | `reason` says whether the branch is gone at the remote or its history was rewritten there. Push it again, or push a commit that goes on from what is here. |
| `the files of the repository's working copy stay as they are; the content is taken up all the same` | Somebody changed files by hand on the machine, or a `git` runs there. Commit or discard the changes that `reason` names. |
| `a change could not be taken up, and is tried again` | Something is wrong with the machine, such as a full disk; `reason` says what. The server tries again each minute. |
| ``the remote has commits that are not here; `whisper pull` gets them`` | This comes after a start. Run `whisper pull`. |
| `the remote has nothing new` | The machine had everything when the server started. If a newer commit is missing, it has not been pushed, or not to the branch of this environment. |
| `the remote could not be asked` | The site is served all the same. `reason` says whether the network, the address, or the [token](secrets.md#the-git-remotes-token) is the cause. |
| `a notice of new commits was taken` | A fetch follows. Read the next line. |
| `a notice of new commits was refused` | `reason` is `missing`, `malformed`, or `wrong` if the host has another secret or `from` names another host, and `time` if a clock is wrong by more than 5 minutes. If you sent no notice, somebody else tried, and nothing happened. |
| `the remote was fetched after a notice` | If nothing follows, the push was to a branch of no environment. |
| `a fetch failed, and is tried again` | `reason` says why, and `next` in how many seconds. To hurry, run `whisper pull`. |
| `fetching is given up until the next notice` | Seven fetches failed. Correct what `reason` says, and run `whisper pull` or push again. |
| none of these | Nothing new came to the machine. Run `whisper pull`, and see whether the host of the repository says that its notices arrive. |

The [metrics](../contributing/observability.md) say the same: `whisper.live.waiting` is 1 for the reason why something waits, `whisper.live.waiting.since` says since when, and `whisper.git.remote.ahead` whether the remote had
more when the server started. The reasons are `configuration`, `invalid`, `refused`, `behind`, `rewritten`, and `missing`. `whisper.git.fetches` and `whisper.live.updates` count what happened, by `outcome`.

The health address answers `200` whatever waits: the site is served.

## Plugins that follow the content

A plugin can be told what visitors find new, changed, or taken away, for example to report it to a search engine: [Hear what changed](extensions.md#hear-what-changed).

The server remembers up to where it told its plugins, in `<site directory>/ops/told.toml`. This file is not in Git, and nothing can make it again:

- Copy the folder `ops/` when you make a backup of the site directory, and put it back while no server runs.
- Without it nothing breaks. Plugins are then not told what changed before the next start.
- Each server of a site has its own, and tells its plugins for itself. With three servers a service hears everything three times, unless the plugin is granted what it needs on one of them only.
