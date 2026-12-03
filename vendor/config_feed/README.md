# Vendored config_feed

This crate is vendored from `buckyos/buckyos`, commit `0623a4b9f4a9f87f3dd552d3e951ea976e0abe31`, directory `src/kernel/config_feed` (AGPL-3.0-only).

The publish-folder writer has one deployment-specific adjustment: item JSON is padded with insignificant trailing whitespace to 12 KiB so this project's cyfs-dir local-link transport can objectify small items. The parsed JSON, JCS-derived `cfgitem` ObjId, snapshot schema, signature rules, and client wire protocol are unchanged.
