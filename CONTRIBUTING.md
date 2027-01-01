# Contributing to Planet

Planet is young and changes every week. Ideas, faults found and code are all
welcome, and an idea told early saves everybody work.

## Start with an issue

- **A fault:** what you did, what you saw, what you expected, the world and
  the version, and a picture when it is something seen.
- **An idea:** what you are building and what stops you. The need matters
  more than the solution, and a solution is welcome beside it.
- Write in English or Portuguese.
- Before code larger than a small fix, wait for an answer on the issue: it
  says whether the idea fits, and who builds it. Some we build ourselves,
  and the issue is closed by the version that carries it.

## Run it

`dev` is the branch to read, run and send to. [README](README.md#run-it)
says what to install.

```sh
git clone -b dev https://github.com/tekne-studio/planet
cd planet
bun run setup
bun run dev
```

Alone, you are the admin of a world of your own.

## Send a change

1. Fork, and branch from `dev`.
2. One subject a pull request, as small as it can be and still be whole.
3. Run `bun run check`, which is what the pull request runs.
4. Open it against `dev`, name its issue, and show it: a picture or a short
   film of before and after, for anything seen.

- Commits follow Conventional Commits, in English:
  `fix(items): keep a part's turn when it is scaled`. They end at their
  content, with no line that credits a tool.
- A fault mended comes with a test that fails without the mend.
- An accepted change may land as a copy of your commit, under your name, and
  the pull request is then closed by hand.

## What we hold to

- **It runs on a weak device:** a phone, a Raspberry Pi, a browser tab. What
  touches every frame, the terrain or the streaming says its numbers from
  `bun run bench`, before and after.
- **The world is the same for everyone:** the generator gives the same
  ground on every machine, and a world that stands never changes by an
  update.
- **A feature is a plugin** when it can be one. The core is what a world is
  made of.
- **The server decides:** each edit is an operation it checks.
- **What is kept is kept for ever:** a field of `proto/` keeps its number
  and its type. A new field is agreed on the issue first.
- **A new dependency** is agreed on the issue first too.

## Sign in

A world alone needs no account: `PLANET_DEV_LEVEL` gives everyone the same
level. People who arrive signed, each with a level, come from a site that
signs them in: [README](README.md#hosted-by-mundos) names the variables.

## Licence

Planet is under the GPL, version 3 only ([LICENSE](LICENSE)), and what you
send is under it too. Send only what is yours to give, files and models
included.
