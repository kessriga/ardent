## Decisions

Keep the declaration, supplied value, and permission to edit independent. An empty display row must not create source
text or change formula inputs. Check the effective `inline` flag separately when rendering the inline list. A present
value such as `false` or `0` is a value.

Use the node path, qualified property and source revision when starting a source edit. Reuse the source action host for
grant checks, plugin preparation, writing, and sync. Preserve rejected drafts and retry only sync if source was already
written. Keep the existing write paths for stored properties, formulas and declaration metadata.

Use the subject and the word `properties` as the viewer title at every depth. Preserve navigation history for going
back, without drawing a breadcrumb. Keep each action's arguments and granting tags available under its list entry.


A project can override the presentation of one existing plugin property under its declaring tag. For
`rust.fn.visibility`, store `show-when-empty` under `tag-extensions.rust.fn.property-overrides.visibility`. This setting
applies to properties inherited from that declaration without redefining their types or granting writes.
