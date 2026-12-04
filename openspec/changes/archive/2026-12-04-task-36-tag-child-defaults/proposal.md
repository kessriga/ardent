## Why

Readers need to set defaults for a child shared by every instance of a parent tag. The catalog already names those
children. Distinct border colors help readers see which edits affect the project.

## What Changes

Open child defaults from the tag catalog, save them in project configuration and resolve their values on matching
children. Give tag and property declaration editors distinct borders.

## Capabilities

### Modified Capabilities

- `ardent-schemas` stores typed defaults under a parent tag.
- `node-tags` resolves child defaults and explicit values.
- `outline-browser` edits child defaults and identifies the scope of an edit.

## Impact

The project config, node property viewer and outline visibility rules change. Existing declarations remain valid.
