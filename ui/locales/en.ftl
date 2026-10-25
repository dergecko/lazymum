## Results of a run

outcome-success = Backed up
outcome-partial-failure = { $count ->
    [one] Backed up, but 1 file couldn't be copied
   *[other] Backed up, but { $count } files couldn't be copied
}
outcome-failed = Failed: { $reason }
outcome-stopped = Stopped, continues where it left off next time
outcome-interrupted = Interrupted because lazymum was closed, continues where it left off next time
outcome-skipped-already-running = Skipped, it was already running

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
rejection-nested-source-folder = { $inner } is already backed up as part of { $outer }.
rejection-no-destinations = Please choose where to back up to.
rejection-duplicate-destination = A backup location is chosen twice.
rejection-no-weekdays = Please choose at least one weekday.
rejection-invalid-time = Please enter a valid time.
rejection-zero-hours = Please choose at least one hour between backups.
rejection-zero-versions = Please keep at least one version.
rejection-not-found = The { $kind } no longer exists.
rejection-name-taken = The name { $name } is already used.
rejection-in-use = It is still used by { $plans }.
rejection-destination-inside-source = { $destination } is inside a folder that is backed up.
rejection-already-running = This backup is already running.
rejection-not-running = This backup is not running.
rejection-storage-unavailable = lazymum can't open its settings right now. Close other lazymum windows and try again. (Details: { $message })
rejection-storage-corrupt = lazymum's settings file is damaged and can't be read. (Details: { $message })
rejection-drive-not-mounted = No drive is plugged in at { $path } anymore.
rejection-drive-cannot-be-marked = The drive at { $path } can't be used for backups: { $problem }.
rejection-zero-page-size = Nothing to show.
rejection-engine-stopped = lazymum stopped working. Please restart it.

entity-source-group = list of folders to back up
entity-destination-group = list of backup locations
entity-plan = backup plan

## History details

trigger-manual = Manual
trigger-schedule = Schedule
trigger-usb-drive = USB drive
destination-usb-drive = USB drive
destination-usb-drive-subfolder = USB drive, { $subfolder }
statistics-no-changes = no changes
statistics-new = { $count } new
statistics-changed = { $count } changed
statistics-deleted = { $count } deleted
failed-files-more = { $count ->
    [one] and 1 more file
   *[other] and { $count } more files
}

## Sizes, durations and times

size-bytes = { $count } bytes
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

# Leading spaces are kept with a quoted placeable, Fluent trims them otherwise.
group-suffix-source = {" "}(folders)
group-suffix-destination = {" "}(destinations)
plan-name-list = { $all-but-last } and { $last }
