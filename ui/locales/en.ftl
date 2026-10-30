## Results of a run

outcome-success = Backed up
outcome-partial-failure = { $count ->
    [one] Backed up, but 1 file couldn't be copied
   *[other] Backed up, but { $count } files couldn't be copied
}
outcome-failed = Failed: { $reason }
outcome-nothing-changed = Nothing changed since the last backup
outcome-stopped = Stopped, continues where it left off next time
outcome-interrupted = Interrupted because lazymum was closed, continues where it left off next time
outcome-skipped-already-running = Skipped, it was already running
outcome-skipped-sync-first = Skipped, another computer backed up newer files. Sync first.
outcome-stopped-started-over = Stopped, the next backup starts over
outcome-interrupted-started-over = Interrupted because lazymum was closed, the next backup starts over
outcome-device-removed-started-over = Failed: the drive was unplugged, the next backup starts over

## Why a run failed

failure-insufficient-space = not enough space. It needs { $required }, but only { $available } are free. Free up space or use a bigger drive
failure-destination-unreachable = the backup location isn't available. Check that the drive is plugged in or the network folder is connected
failure-device-removed = the drive was unplugged. Plug it in again to continue the backup
failure-destination-inside-source = { $destination } is inside a folder that is backed up. Choose a place outside the backed up folders
failure-file-system = couldn't write { $path }, { $problem }

## Why a file couldn't be backed up

problem-permission-denied = lazymum isn't allowed to read or write it, or another program has it open
problem-not-found = it no longer exists
problem-no-space-left = the drive is full
problem-already-exists = something with the same name is in the way
problem-too-large = it's too large for this drive, which stores at most { $maximum } per file
problem-symbolic-links-not-supported = it's a link, and this drive can't store links
problem-other = the system reported: { $message }

## Why a request was refused

rejection-empty-name = Please enter a name.
rejection-name-too-long = The name can have at most { $maximum } characters.
rejection-invalid-folder = { $path } is not a valid folder.
rejection-invalid-subfolder = { $subfolder } is not a valid folder on the drive.
rejection-no-source-folders = Please choose at least one folder to back up.
rejection-duplicate-source-folder = { $path } is chosen twice.
rejection-duplicate-source-name = Two folders would be saved as { $name }.
rejection-invalid-source-name = The backup names a folder { $name }, which can't be used here.
rejection-nested-source-folder = { $inner } is already backed up as part of { $outer }.
rejection-no-destinations = Please choose where to back up to.
rejection-duplicate-destination = A backup location is chosen twice.
rejection-no-weekdays = Please choose at least one weekday.
rejection-invalid-time = Please enter a valid time.
rejection-zero-hours = Please choose at least one hour between backups.
rejection-versions-out-of-range = Please keep between 1 and { $maximum } versions.
rejection-not-found = The { $kind } no longer exists.
rejection-name-taken = The name { $name } is already used.
rejection-in-use = It is still used by { $plans }.
rejection-plan-already-set-up = This plan is already set up on this computer.
rejection-destination-inside-source = { $destination } is inside a folder that is backed up.
rejection-folder-already-saved = { $path } is saved as a backup place already.
rejection-not-a-folder = Only a folder can be moved. A drive is found wherever it is plugged in.
rejection-already-running = This backup is already running.
rejection-sync-waiting = { $computer } backed up newer files. Sync them here first.
rejection-not-running = This backup is not running.
rejection-storage-unavailable = lazymum can't open its settings right now. Close other lazymum windows and try again. (Details: { $message })
rejection-storage-corrupt = lazymum's settings file is damaged and can't be read. (Details: { $message })
rejection-drive-not-mounted = No drive is plugged in at { $path } anymore.
rejection-drive-cannot-be-marked = The drive at { $path } can't be used for backups: { $problem }.
rejection-autostart-failed = lazymum couldn't change whether it starts with the computer. (Details: { $message })
rejection-zero-page-size = Nothing to show.
rejection-engine-stopped = lazymum stopped working. Please restart it.

entity-backup-place = backup place
entity-plan = backup plan

## History details

trigger-manual = Manual
trigger-schedule = Schedule
trigger-usb-drive = USB drive
trigger-sync = Sync from another computer
destination-in-place = { $place }, folder { $subfolder }
destination-unknown-place = a removed backup place
statistics-no-changes = no changes
statistics-new = { $count } new
statistics-changed = { $count } changed
statistics-deleted = { $count } deleted
failed-files-more = { $count ->
    [one] and 1 more file
   *[other] and { $count } more files
}

## When a plan runs

schedule-manual = Only manually
schedule-daily = Every day at { $time }
schedule-weekly = { $days } at { $time }
schedule-hours = { $hours ->
    [one] Every hour
   *[other] Every { $hours } hours
}

## Sizes, durations and times

size-bytes = { $count } bytes
# Separates the whole from the fractional part in sizes like 1.5 GB.
decimal-separator = .
remaining-under-a-minute = less than a minute
remaining-minutes = { $count ->
    [one] about 1 minute
   *[other] about { $count } minutes
}
remaining-hours = { $count ->
    [one] about 1 hour
   *[other] about { $count } hours
}
duration-seconds = { $seconds } s
duration-minutes = { $minutes } min
duration-hours = { $hours } h { $minutes } min
day-today = Today { $time }
day-yesterday = Yesterday { $time }
day-tomorrow = Tomorrow { $time }
# A strftime pattern for a date with time.
date-and-time-format = %Y-%m-%d %H:%M

## Names the wizard suggests

plan-name-list = { $others } and { $last }

## Common buttons

button-close = Close
button-dismiss = Dismiss
button-cancel = Cancel
button-open = Open
button-back-to-plans = Back to plans

## Sidebar

sidebar-plans = Backup plans
sidebar-places = Backup places
sidebar-settings = Settings
sidebar-status-no-plans = Nothing backed up yet
sidebar-status-no-plans-explanation = Relax, we'll take care of it once you make a plan.
sidebar-status-backed-up = All backups are fine
sidebar-status-backed-up-explanation = Your important files are safe.
sidebar-status-running = A backup is running
sidebar-status-running-explanation = lazymum is copying your files right now.
sidebar-status-not-backed-up-yet = Not everything is backed up yet
sidebar-status-not-backed-up-yet-explanation = Start a backup to keep your files safe.
sidebar-status-needs-attention = A backup needs a look
sidebar-status-needs-attention-explanation = The plans show what happened.
sidebar-status-failed = A backup failed
sidebar-status-failed-explanation = The plans show what went wrong.

## Plan list

home-heading = Your backup plans
home-explanation = What gets backed up, when, and where it goes.
home-set-up-from-backup = Set up from a backup
home-new-plan = +  Create new plan
home-no-plans = No backup plans yet.
home-no-plans-explanation = Create a plan and then you can go back to relaxing!
home-create-first-plan = +  Create your first plan
home-unopened-folder = The file manager could not open { $folder }.
plan-running = Running
plan-latest = { $outcome }, { $moment }
plan-latest-heading = Latest backup
plan-backed-up-to-some = { $total ->
    [one] Backed up to { $count } of 1 place
   *[other] Backed up to { $count } of { $total } places
}
plan-not-backed-up-yet = Not backed up yet
plan-drive-ready = { $drive } connected, ready
plan-next-backup = Next backup: { $moment }
plan-progress = { $percent } %
plan-progress-with-estimate = { $percent } %, { $remaining } left
plan-progress-done = Done
plan-backup-now = Backup Now
plan-resume = Resume
plan-starting = Starting…
plan-stop = Stop
plan-stopping = Stopping…
plan-start-over = Start over
plan-sync = Sync
plan-sync-waiting = { $computer } backed up newer files { $moment }
plan-sync-first-question = { $computer } backed up newer files. Sync them here first, so your backup doesn't hide them? Changes made here are kept as a version.
plan-sync-replaced = { $count ->
    [one] 1 file had changed on both computers. The other computer's version is used here, yours is kept in the backup made just before the sync.
   *[other] { $count } files had changed on both computers. The other computer's version is used here, yours are kept in the backup made just before the sync.
}
plan-back-up-anyway = Back up anyway
plan-history = History
plan-edit = Edit
plan-edit-while-running = A running backup can't be changed. Stop it or wait until it's finished.
plan-open-backup-folder = Open backup folder
plan-keeps = { $count ->
    [one] Keeps only the latest backup. Older ones are deleted automatically.
   *[other] Keeps the last { $count } backups. Older ones are deleted automatically.
}
snapshot-not-available = not available right now
snapshot-none-yet = no finished backup yet

## History

history-heading = History of { $plan }
history-explanation = Every backup of this plan, the newest first.
history-loading = Loading…
history-empty = Not backed up yet.
history-column-when = When
history-column-trigger = Trigger
history-column-destination = Destination
history-column-result = Result
history-column-files = Files
history-column-copied = Copied
history-column-took = Took
history-load-older = Load older runs
history-running = Running
history-sync-replaced = Changed on both computers. Your version is kept in the backup made just before this sync:

## Backup places

places-heading = Backup places
places-explanation = All the safe places where lazymum stores your files. A USB drive is recognized wherever it is plugged in.
places-add-folder = +  Add folder…
places-looking = Looking for backup places…
places-none = No backup places yet. Add a folder, or plug in a USB drive.
places-new-folder = New backup place
places-rename = Rename
places-name = Name:
places-not-available = Not available right now
places-not-plugged-in = Not plugged in
places-free-space = { $size } free
places-used-by = Used by { $plans }
places-unused = Not used by any plan yet
places-change-folder = Change folder…
places-delete = Delete
places-delete-used = Plans still back up here. Remove it from them first. Backups already in it stay.
places-new-drives = Plugged in, not used yet
places-new-drives-explanation = Drives plugged in right now that lazymum doesn't back up to yet.

## Drives

drives-name = Name:
drives-saving = Saving…
drives-save = Save
drives-use-for-backups = Use for backups…
drives-not-writable = lazymum can't write to this drive.
drives-full-copies = Each version is a full copy, so this drive fills up faster.
drives-file-size-limit = Files over { $maximum } can't be stored.

## New-plan wizard

wizard-heading = New backup plan
wizard-explanation = Let's set up a routine that keeps your files safe.
wizard-step = Step { $number } of 5
wizard-title-source-folders = What should be backed up?
wizard-title-destinations = Where should the backup go?
wizard-title-schedule = When should it run?
wizard-title-versions = How many versions should be kept?
wizard-title-summary = Name and check
wizard-add-folder = + Add folder…
wizard-add-place = + Add backup place
wizard-add-new-folder = + New folder…
wizard-place-subfolder = Folder inside:
wizard-place-subfolder-hint = the place itself
wizard-new-folder-note = new, saved as a backup place with the plan
wizard-source-folders-explanation = Add one or more folders. Everything inside them is backed up.
wizard-destinations-explanation = A saved backup place, like a folder, a mounted network share or a USB drive, or a new folder. Places are managed under "Backup places".
wizard-keep-the-last = Keep the last
wizard-backups = backups
wizard-versions-explanation = Older ones are deleted automatically. Files that didn't change take no extra space.
wizard-versions-example = Example: with { $count }, the oldest backup is deleted once backup number { $next } is finished.
wizard-back = Back
wizard-next = Next
wizard-creating = Creating…
wizard-create = Create plan
wizard-when-plugged-in = When the drive is plugged in:
wizard-start-at-once = Start the backup
wizard-ask-first = Ask me first
wizard-manual = Only when I click "Backup Now"
wizard-daily = Every day at
wizard-weekly = On these days:
wizard-at = at
wizard-every = Every
wizard-hours = hours
wizard-schedule-explanation = lazymum takes care of it in the background while it is open. A backup missed while it was closed runs when it starts.
wizard-name = Name of the plan
wizard-summary-backs-up = Backs up
wizard-summary-to = To
wizard-summary-when = When
wizard-summary-keeps = Keeps
wizard-summary-explanation = Give the plan a name and check that everything is right.
wizard-summary-versions = { $count ->
    [one] the last backup
   *[other] the last { $count } backups
}
weekday-monday = Mo
weekday-tuesday = Tu
weekday-wednesday = We
weekday-thursday = Th
weekday-friday = Fr
weekday-saturday = Sa
weekday-sunday = Su

## Editing a plan

editor-heading = Edit { $plan }
editor-explanation = Changes apply from the next backup.
editor-loading = Loading…
editor-removed-destinations = A place you remove keeps the backups already on it. lazymum no longer deletes old ones there.
editor-save = Save changes
editor-saving = Saving…
editor-delete = Delete plan
editor-delete-question = Delete { $plan }? Backups already made stay where they are.
editor-delete-confirm = Delete
editor-deleting = Deleting…

## Language

language-switch = English. Click for German (Deutsch).

## Settings

settings-heading = Settings
settings-explanation = How lazymum itself behaves.
settings-startup = Starting
settings-starts-with-computer = Start lazymum with the computer
settings-starts-with-computer-explanation = lazymum then opens when you log in, so scheduled backups and drives that start backups work without opening it yourself.
settings-language = Language
settings-language-system = Same as the computer
settings-language-english = English
settings-language-german = Deutsch

## Setting up a plan from a backup

adoption-heading = Set up from a backup
adoption-explanation = Use a plan another computer backs up, so both computers share the same files.
adoption-where = Where are the backups?
adoption-pick-folder = Choose folder
adoption-looking = Looking for backups…
adoption-none-found = There are no lazymum backups here.
adoption-found = Plans found
adoption-unnamed-plan = Plan without a name
adoption-newest-backup = Backed up by { $computer } { $moment }: { $folders }
adoption-unknown-computer = another computer
adoption-no-backup-yet = Not backed up yet
adoption-set-up-here = Already on this computer
adoption-choose = Set up here
adoption-name = Name
adoption-folders = Folders on this computer
adoption-folders-explanation = Choose where each folder of the backup is on this computer. Syncing makes it hold what the backup holds.
adoption-folder-not-chosen = not chosen yet
adoption-choose-folder = Choose
adoption-versions = Versions to keep
adoption-set-up = Set up plan
adoption-setting-up = Setting up…
adoption-after = Then press Sync on the plan to bring the files here.

## Title bar
window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore
window-close = Close
