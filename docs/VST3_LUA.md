# VST3 Lua Actions

`vst3.script '/path/action.lua'` executes **a single action** returned by the script.
It is also available under `[+]` → **Run VST3 Lua Action…**. Lua receives `tracks`—the
same snapshot of tracks and FX nodes passed to `track.script`—and `track_revision`.
Use `tracks[n].id` and `fx[n].id` as stable handles: visible selection can change without
redirecting the action. If the session changes between reading and applying, the action is
discarded and can be run again.

```lua
return {
  op = "instrument.load",
  track = tracks[6].id,
  path = "/path/Synth.vst3",
  -- class = "Class ID" -- optional in bundles with multiple classes
}
```

To insert an effect on that track, use `op = "effect.load"` with `track` and `path`;
`after = fx_id` is optional and connects the effect after that node. Without `after`, it
is appended at the root of Track FX. The bundle must contain an effect; if it contains
several, the first one returned by the scan is used.

Supported configuration operations: `effect.toggle`, `effect.remove` (fields `track`,
`fx`), `effect.rename` (adds `name`), `track.level`, and `track.pan` (add `value` from
0 to 100). Configuration uses the same controllers as the FX tree and track controls.
An invalid script leaves the session untouched. Loading runs in the background and
re-validates the track and connection before publishing the plugin; a load failure
preserves the previous instrument or chain.

The script receives neither COM interfaces nor access to processing functions. There is no
Lua editing of internal VST3 parameters, sample-accurate automation, PDC, VST3 export, or
saving/restoring of plugin state. Loading and auditioning real plugins still require
interactive verification.
