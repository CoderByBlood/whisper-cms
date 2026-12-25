# Contract: HTTP

| Request | Without a front page | Front page and posts page visible | Front page visible, no posts page | Front page hidden |
| ------- | -------------------- | --------------------------------- | --------------------------------- | ----------------- |
| `/` | posts, also when there are none | the page | the page | posts |
| `/page/2/` | posts, if there are so many | 301 to `/news/page/2/` | 404 | posts |
| `/welcome/` | the page | 301 to `/` | 301 to `/` | 404 |
| `/news/` | the page | posts, also when there are none | the page | the page |
| `/news/page/2/` | 404 | posts | 404 | 404 |
| `/feed/` | the posts' feed | the same | the same | the same |
| `/news/feed/` | 404 | 301 to `/feed/` | 404 | 404 |

Pages below `welcome` keep their addresses. A status of a plugin and its page are as before.

## With `whisper serve --development` only

`X-Whisper-Template: category-guides/boats -, category-boats -, category used`: the names in order, up to the one that was used; after 4,096 bytes `+N more`. The mode does not start on a server that others can reach.
