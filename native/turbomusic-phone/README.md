# TurboMusic's native phone app: test builds

The app's source is in TurboNZL/turbomusic (`apps/phone` and `native/phone`). It is built, used on an emulator and released from here, so that its test
builds never reach the phones of the people who use today's TurboMusic.

`BUILD` says which commit of turbomusic is built, and on its second line `release` or `try`. Pushing a change to it starts the workflow.
