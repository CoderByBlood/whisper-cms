# Live content

A running server shows new content without a restart. It looks at its own copy of the repository once a minute, checks what
is new there as [`whisper pull`](usage.md#whisper-pull---environment-name---format-humanjson) does, and serves it. Visitors notice nothing but the new content: no request is refused, and
each page is wholly from before or wholly from after.

It never asks the remote by itself, but for once after its start, to say in the log whether it is behind. So new commits must come to the machine in one of two ways:

- **By hand**, or by a job of yours: `whisper pull` in the site's folder. A plain `git pull` in `<site directory>/repository` works too. The change is there within a minute.
- **By a notice**: the host of your repository [tells the server](#tell-the-server-of-new-commits) of each push, and the change is there within seconds.

**What you push is public within seconds**, or within a minute, once it is pulled. Keep what is not finished a `draft`, or on a branch that is not that of an environment.

## What comes into force by itself

| A commit that changes | What happens |
| --------------------- | ------------ |
| `content/`, `media/`, or anything else that is not named below | The content that changed is served. |
| `site.toml`, `policy/`, `extensions/`, or `settings/` | The server makes a second instance of the whole site beside the present one. Visitors get it once it is ready. |

- Such a change comes into force as a whole, with all that is new in the repository by then. Nothing is ever served in part.
- No request is refused or cut for it. Whoever is served by the former instance still gets their answer from it, and it ends when the last one has, or after 10 minutes.
- **If the second instance cannot be made, the site stays as it is**, and the log says [why](#why-is-my-post-not-there). The commit waits then, and everything after it too. Push a commit that corrects the change, or one that takes it back (`git revert`).
- The names and other data of authors are in `policy/identities.toml`, so a change of an author makes a new instance as well.
- **Taking away a right in `policy/`, or the trust in a publisher, always takes effect**, even if an extension cannot work without it. The site then goes on without that extension, and the log has a warning. If it is the theme, visitors get the built-in pages. Anything else that keeps an extension from being loaded, such as a damaged file, stops the change.
- For the time of the change the server needs memory for two instances, and disk space for two indexes. With 100,000 items it takes from ten seconds to some minutes, in which visitors get the site as it was, and the server may need 1 GB of memory.

What is not in the repository still needs a restart:

- the [settings of the machine](configuration.md#local-instance-settings), and a new version of WhisperCMS;
- a changed [secret](secrets.md), unless a change of the configuration makes a new instance anyway. Only the token of the Git remote is read each time the remote asks for it.

## When the server starts again

A restart serves the newest verified commit that the machine has. It does not pull: only the very first start gets the repository from the remote. To
go to the newest state of the remote, run `whisper pull` and then restart.

If that commit has a mistake that a running server would not have taken up either, the start serves the commit that was served last. It warns:

```text
warning: the newest commit … is not served: …
  = help: … is served, as before; correct the newest in another commit, and check that with `whisper validate`
```

- With `--format json`, `held_back` has that commit, the `step` that failed, and the `reason`. It is `null` if the newest is served.
- **A server that starts is no proof that the newest commit works.** A script that publishes a change runs `whisper validate` before the push, and afterwards looks at `held_back`, the log, or the metric `whisper.live.waiting`.
- A commit that takes away an extension or its rights, and has a mistake elsewhere, takes nothing away. The extension stays in force, also after a restart, until a commit without a mistake comes. The log says so each day.
- What passes by itself, such as a full disk, ends the start with an error instead: start it again.
- A first start, or one for another environment, has nothing to come back to, and ends with the error.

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
| `a commit changes the configuration; a new instance is made for it` | Wait for one of the next two lines. `changed` says what is different. |
| `the new instance serves the site` | Nothing: the change is in force, with all content that came before it. |
| `a change of the configuration is not in force, and the site is served as before` | `reason` says why, and `step` how far it came. Lines `a problem of a file` say where. Correct it in a new commit. If there is `next`, something may pass by itself, such as a full disk, and it is tried again then: six times at most, after 1, 2, 4, 8, 16, and 32 minutes. |
| `the newest commit is not served, and the site is that of an earlier one, also after a start` | The server was started while the newest commit had a mistake, and serves the one before. `reason` and `step` say what to correct in a new commit, as above. |
| `… is no longer in force, as the policy of the site does not allow it any more` | A commit took away a right that the extension needs, or the trust in its publisher. If that was not meant, grant it again in a new commit. |
| `a start cannot come back to what is served now` | The folder `ops/` cannot be written; `reason` says why. The site is served, but the next start will not know this commit. |
| `the former instance has ended` | Nothing. `unfinished=true` says that somebody still loaded something after 10 minutes; a download goes on all the same. |
| `the server stops, so its new instance serves nobody` | Nothing. A commit came while the server was stopping. The next start serves it. |
| `the content of a commit is invalid, and is not served` | The lines `a problem of a file` after it say where, and what is wrong. Correct that in a new commit. `whisper validate` shows the same before you push. |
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
| `warning: …` with a `commit` | What a start would say on the terminal, about the instance that is made. The site is served all the same. |
| none of these | Nothing new came to the machine. Run `whisper pull`, and see whether the host of the repository says that its notices arrive. |

The [metrics](../contributing/observability.md) say the same: `whisper.live.waiting` is 1 for the reason why something waits, `whisper.live.waiting.since` says since when, and `whisper.git.remote.ahead` whether the remote had
more when the server started. The reasons are `swap` for a change of the configuration, `invalid`, `refused`, `behind`, `rewritten`, and `missing`. `whisper.git.fetches`, `whisper.live.updates`, and `whisper.instance.swaps` count what happened, by `outcome`.

The health address answers `200` whatever waits: the site is served.

## Plugins that follow the content

A plugin can be told what visitors find new, changed, or taken away, for example to report it to a search engine: [Hear what changed](extensions.md#hear-what-changed).

The server remembers up to where it told its plugins, in `<site directory>/ops/told.toml`, and which commit it served last, in `ops/served.toml`. These files are not in Git, and nothing can make them again:

- Copy the folder `ops/` when you make a backup of the site directory, and put it back while no server runs.
- Without them nothing breaks. Plugins are then not told what changed before the next start, and a start cannot come back to the commit that was served last.
- If the server cannot work out what changed, for example as an index cannot be read, it says so in the log and goes on. Plugins are not told of those changes later.
- Each server of a site has its own, and tells its plugins for itself. With three servers a service hears everything three times, unless the plugin is granted what it needs on one of them only.
