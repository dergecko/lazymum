# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.5](https://github.com/dergecko/lazymum/compare/v0.1.3...v0.1.5) - 2026-10-30

### Other

- *(infrastructure)* drop the missing folder free space test that differs on windows

## [0.1.3](https://github.com/dergecko/lazymum/compare/v0.1.2...v0.1.3) - 2026-10-30

### Added

- *(domain)* tell automatic triggers and the origin of an unfinished snapshot

### Fixed

- *(infrastructure)* ask the folder for free space so network shares work

### Other

- *(application)* retry an unreadable drive marker after fixed delays
- *(domain)* add up change counts
- *(domain)* find the manifest and snapshot info inside a snapshot folder
- *(domain)* find snapshot folders inside a plan folder
- *(domain)* name a folder place in the domain
- *(domain)* group schedule, retention and usb trigger mode as plan settings
- *(domain)* let a destination find its folder below its place
- *(domain)* clamp a run's finish time to its start
- *(application)* inline the single use of plans_matching
- *(application)* let the run scope and the record decide in a backup run

## [0.1.2](https://github.com/dergecko/lazymum/compare/v0.1.1...v0.1.2) - 2026-10-29

### Added

- *(application)* offer a sync only when the files differ
- *(application)* write no snapshot when nothing changed
- store markers and snapshot infos as JSON

### Other

- read and write markers through the backup metadata port

## [0.1.1](https://github.com/dergecko/lazymum/compare/v0.1.0...v0.1.1) - 2026-10-28

### Added

- tell which files changed on both computers when syncing
- ask to sync first when backup now finds a newer backup of another computer
- keep unfinished snapshots of other computers
- *(application)* write the plan marker and snapshot info during a backup
- give the computer an id and a name
- *(application)* store each source under its name in the snapshot
- *(lazymum)* open no console window on windows and show startup errors in a dialog

### Other

- *(lazymum)* sync two computers through one place
- keep the folders and destinations in the plan instead of separate groups
- *(lazymum)* embed version information in the windows executable

## [0.1.0](https://github.com/dergecko/lazymum/releases/tag/v0.1.0) - 2026-10-28

### Added

- manage backup places on their own screen
- let the operating system start lazymum at login through a port
- switch the window's language with a flag, from the command line or by the system
- store the user's preferences
- choose per plan what a plugged-in drive does
- list mounted volumes and reach registered drives through the ports
- *(application)* name plan folders after the plan and find them by their marker
- choose the database from the command line, the environment or the local data folder
- *(ui)* show plans with their state and main button, wired to the engine

### Fixed

- *(infrastructure)* find the drive of Windows paths in their extended form

### Other

- name the module connecting the window to the engine after what it does
- *(application)* call a run in the background a background run
- *(lazymum)* depend on the domain only in tests
- name environment settings LAZYMUM__* and report a typed settings error
- run the whole app on real files and a real database
- rename app crate to lazymum
