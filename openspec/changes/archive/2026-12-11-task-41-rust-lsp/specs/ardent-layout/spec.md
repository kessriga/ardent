## MODIFIED Requirements

### Requirement: User data and cache

`.ardent/` SHALL hold user data in `config.yaml`, `plugins/`, and `views/`, and derived data only in `cache/`. Ardent
SHALL initialize `.ardent/.gitignore` with `/cache/`, `/.pending-workspace-edit.yaml` and `/.workspace-moves/`. Before
recording approval in an existing project it SHALL protect the record and captured sources from ordinary Git staging and
preserve the user's ignore rules. Only the approving user SHALL have access to the staged and published recovery record.

#### Scenario: Git status after a sync

- **WHEN** a sync has written structure files and the backlink index in a git repository
- **THEN** `git status` lists no file under `.ardent/cache/`

#### Scenario: A workspace write stops in an existing project

- **WHEN** an approved edit leaves a recovery record in a project initialized with only `/cache/` ignored
- **THEN** ordinary Git staging omits the private record and preserves existing ignore rules

#### Scenario: Clear the cache during a module move

- **WHEN** a module source is in private move storage and the user clears `.ardent/cache/` before restarting Ardent
- **THEN** the captured source remains in an owner-only directory under `.ardent/.workspace-moves/`
- **AND** sync can use the approved move record to recover it
