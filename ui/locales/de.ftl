## Ergebnisse eines Laufs

outcome-success = Gesichert
outcome-partial-failure = { $count ->
    [one] Gesichert, aber 1 Datei konnte nicht kopiert werden
   *[other] Gesichert, aber { $count } Dateien konnten nicht kopiert werden
}
outcome-failed = Fehlgeschlagen: { $reason }
outcome-nothing-changed = Seit der letzten Sicherung hat sich nichts geändert
outcome-stopped = Angehalten, macht beim nächsten Mal dort weiter
outcome-interrupted = Unterbrochen, weil lazymum geschlossen wurde, macht beim nächsten Mal dort weiter
outcome-skipped-already-running = Übersprungen, lief bereits
outcome-skipped-sync-first = Übersprungen, ein anderer Computer hat neuere Dateien gesichert. Erst abgleichen.
outcome-stopped-started-over = Angehalten, die nächste Sicherung beginnt neu
outcome-interrupted-started-over = Unterbrochen, weil lazymum geschlossen wurde, die nächste Sicherung beginnt neu
outcome-device-removed-started-over = Fehlgeschlagen: das Laufwerk wurde abgezogen, die nächste Sicherung beginnt neu

## Warum ein Lauf fehlschlug

failure-insufficient-space = nicht genug Platz. Benötigt werden { $required }, frei sind nur { $available }. Platz schaffen oder ein größeres Laufwerk verwenden
failure-destination-unreachable = das Sicherungsziel ist nicht erreichbar. Prüfen, ob das Laufwerk angesteckt oder der Netzwerkordner verbunden ist
failure-device-removed = das Laufwerk wurde abgezogen. Wieder anstecken, um die Sicherung fortzusetzen
failure-destination-inside-source = { $destination } liegt in einem Ordner, der gesichert wird. Einen Ort außerhalb der gesicherten Ordner wählen
failure-file-system = { $path } konnte nicht geschrieben werden, { $problem }

## Warum eine Datei nicht gesichert wurde

problem-permission-denied = lazymum darf sie nicht lesen oder schreiben, oder ein anderes Programm hat sie geöffnet
problem-not-found = sie existiert nicht mehr
problem-no-space-left = das Laufwerk ist voll
problem-already-exists = etwas mit demselben Namen ist im Weg
problem-too-large = sie ist zu groß für dieses Laufwerk, es speichert höchstens { $maximum } pro Datei
problem-symbolic-links-not-supported = sie ist eine Verknüpfung, und dieses Laufwerk kann keine Verknüpfungen speichern
problem-other = das System meldete: { $message }

## Warum eine Anfrage abgelehnt wurde

rejection-empty-name = Bitte einen Namen eingeben.
rejection-name-too-long = Der Name darf höchstens { $maximum } Zeichen haben.
rejection-invalid-folder = { $path } ist kein gültiger Ordner.
rejection-invalid-subfolder = { $subfolder } ist kein gültiger Ordner auf dem Laufwerk.
rejection-no-source-folders = Bitte mindestens einen Ordner zum Sichern wählen.
rejection-duplicate-source-folder = { $path } ist doppelt gewählt.
rejection-duplicate-source-name = Zwei Ordner würden als { $name } gesichert.
rejection-invalid-source-name = Die Sicherung nennt einen Ordner { $name }, der hier nicht verwendet werden kann.
rejection-nested-source-folder = { $inner } wird schon als Teil von { $outer } gesichert.
rejection-no-destinations = Bitte wählen, wohin gesichert werden soll.
rejection-duplicate-destination = Ein Sicherungsziel ist doppelt gewählt.
rejection-no-weekdays = Bitte mindestens einen Wochentag wählen.
rejection-invalid-time = Bitte eine gültige Uhrzeit eingeben.
rejection-zero-hours = Bitte mindestens eine Stunde zwischen den Sicherungen wählen.
rejection-versions-out-of-range = Bitte zwischen 1 und { $maximum } Versionen behalten.
rejection-not-found = { $kind } existiert nicht mehr.
rejection-name-taken = Der Name { $name } wird schon verwendet.
rejection-in-use = Wird noch verwendet von { $plans }.
rejection-plan-already-set-up = Dieser Plan ist auf diesem Computer schon eingerichtet.
rejection-destination-inside-source = { $destination } liegt in einem Ordner, der gesichert wird.
rejection-folder-already-saved = { $path } ist schon als Sicherungsort gespeichert.
rejection-not-a-folder = Nur ein Ordner kann verschoben werden. Ein Laufwerk wird gefunden, wo immer es angesteckt ist.
rejection-already-running = Diese Sicherung läuft bereits.
rejection-sync-waiting = { $computer } hat neuere Dateien gesichert. Bitte erst hierher abgleichen.
rejection-not-running = Diese Sicherung läuft nicht.
rejection-storage-unavailable = lazymum kann seine Einstellungen gerade nicht öffnen. Andere lazymum-Fenster schließen und erneut versuchen. (Details: { $message })
rejection-storage-corrupt = Die Einstellungsdatei von lazymum ist beschädigt und kann nicht gelesen werden. (Details: { $message })
rejection-drive-not-mounted = Unter { $path } ist kein Laufwerk mehr angesteckt.
rejection-drive-cannot-be-marked = Das Laufwerk unter { $path } kann nicht für Sicherungen verwendet werden: { $problem }.
rejection-autostart-failed = lazymum konnte nicht ändern, ob es mit dem Computer startet. (Details: { $message })
rejection-zero-page-size = Nichts anzuzeigen.
rejection-engine-stopped = lazymum funktioniert nicht mehr. Bitte neu starten.

entity-backup-place = Der Sicherungsort
entity-plan = Der Sicherungsplan

## Details im Verlauf

trigger-manual = Von Hand
trigger-schedule = Zeitplan
trigger-usb-drive = USB-Laufwerk
trigger-sync = Abgleich von einem anderen Computer
destination-in-place = { $place }, Ordner { $subfolder }
destination-unknown-place = ein entfernter Sicherungsort
statistics-no-changes = keine Änderungen
statistics-new = { $count } neu
statistics-changed = { $count } geändert
statistics-deleted = { $count } gelöscht
failed-files-more = { $count ->
    [one] und 1 weitere Datei
   *[other] und { $count } weitere Dateien
}

## Wann ein Plan läuft

schedule-manual = Nur von Hand
schedule-daily = Jeden Tag um { $time }
schedule-weekly = { $days } um { $time }
schedule-hours = { $hours ->
    [one] Jede Stunde
   *[other] Alle { $hours } Stunden
}

## Größen, Dauern und Zeiten

size-bytes = { $count } Bytes
# Separates the whole from the fractional part in sizes like 1,5 GB.
decimal-separator = ,
remaining-under-a-minute = weniger als eine Minute
remaining-minutes = { $count ->
    [one] etwa 1 Minute
   *[other] etwa { $count } Minuten
}
remaining-hours = { $count ->
    [one] etwa 1 Stunde
   *[other] etwa { $count } Stunden
}
duration-seconds = { $seconds } s
duration-minutes = { $minutes } min
duration-hours = { $hours } h { $minutes } min
day-today = Heute { $time }
day-yesterday = Gestern { $time }
day-tomorrow = Morgen { $time }
# A strftime pattern for a date with time.
date-and-time-format = %d.%m.%Y %H:%M

## Namen, die der Assistent vorschlägt

plan-name-list = { $others } und { $last }

## Gemeinsame Schaltflächen

button-close = Schließen
button-dismiss = Ausblenden
button-cancel = Abbrechen
button-open = Öffnen
button-back-to-plans = Zurück zu den Plänen

## Seitenleiste

sidebar-plans = Sicherungspläne
sidebar-places = Sicherungsorte
sidebar-settings = Einstellungen
sidebar-status-no-plans = Noch nichts gesichert
sidebar-status-no-plans-explanation = Entspann dich, wir kümmern uns darum, sobald du einen Plan erstellt hast.
sidebar-status-backed-up = Alle Sicherungen in Ordnung
sidebar-status-backed-up-explanation = Die wichtigen Dateien sind sicher.
sidebar-status-running = Eine Sicherung läuft
sidebar-status-running-explanation = lazymum kopiert gerade Dateien.
sidebar-status-not-backed-up-yet = Noch nicht alles gesichert
sidebar-status-not-backed-up-yet-explanation = Eine Sicherung starten, damit die Dateien sicher sind.
sidebar-status-needs-attention = Eine Sicherung braucht einen Blick
sidebar-status-needs-attention-explanation = Die Pläne zeigen, was passiert ist.
sidebar-status-failed = Eine Sicherung ist fehlgeschlagen
sidebar-status-failed-explanation = Die Pläne zeigen, was schiefging.

## Liste der Pläne

home-heading = Sicherungspläne
home-explanation = Was gesichert wird, wann und wohin.
home-set-up-from-backup = Aus einer Sicherung einrichten
home-new-plan = +  Neuen Plan erstellen
home-no-plans = Noch keine Sicherungspläne.
home-no-plans-explanation = Erstelle einen Plan und dann kannst du dich wieder entspannen!
home-create-first-plan = +  Ersten Plan erstellen
home-unopened-folder = Der Dateimanager konnte { $folder } nicht öffnen.
plan-running = Läuft
plan-latest = { $outcome }, { $moment }
plan-latest-heading = Letzte Sicherung
plan-backed-up-to-some = Auf { $count } von { $total } Orten gesichert
plan-not-backed-up-yet = Noch nicht gesichert
plan-drive-ready = { $drive } angesteckt, bereit
plan-next-backup = Nächste Sicherung: { $moment }
plan-progress = { $percent } %
plan-progress-with-estimate = { $percent } %, noch { $remaining }
plan-progress-done = Fertig
plan-backup-now = Jetzt sichern
plan-resume = Fortsetzen
plan-starting = Startet…
plan-stop = Anhalten
plan-stopping = Hält an…
plan-start-over = Neu beginnen
plan-sync = Abgleichen
plan-sync-waiting = { $computer } hat { $moment } neuere Dateien gesichert
plan-sync-first-question = { $computer } hat neuere Dateien gesichert. Erst hierher abgleichen, damit deine Sicherung sie nicht verdeckt? Änderungen auf diesem Computer bleiben als Version erhalten.
plan-sync-replaced = { $count ->
    [one] 1 Datei wurde auf beiden Computern geändert. Hier gilt jetzt die Version des anderen Computers, deine bleibt in der Sicherung direkt vor dem Abgleich erhalten.
   *[other] { $count } Dateien wurden auf beiden Computern geändert. Hier gilt jetzt die Version des anderen Computers, deine bleiben in der Sicherung direkt vor dem Abgleich erhalten.
}
plan-back-up-anyway = Trotzdem sichern
plan-history = Verlauf
plan-edit = Bearbeiten
plan-edit-while-running = Eine laufende Sicherung kann nicht geändert werden. Erst anhalten oder abwarten, bis sie fertig ist.
plan-open-backup-folder = Sicherungsordner öffnen
plan-keeps = { $count ->
    [one] Behält nur die letzte Sicherung. Ältere werden automatisch gelöscht.
   *[other] Behält die letzten { $count } Sicherungen. Ältere werden automatisch gelöscht.
}
snapshot-not-available = gerade nicht erreichbar
snapshot-none-yet = noch keine fertige Sicherung

## Verlauf

history-heading = Verlauf von { $plan }
history-explanation = Jede Sicherung dieses Plans, die neueste zuerst.
history-loading = Wird geladen…
history-empty = Noch nicht gesichert.
history-column-when = Wann
history-column-trigger = Auslöser
history-column-destination = Ziel
history-column-result = Ergebnis
history-column-files = Dateien
history-column-copied = Kopiert
history-column-took = Dauer
history-load-older = Ältere Läufe laden
history-running = Läuft
history-sync-replaced = Auf beiden Computern geändert. Deine Version bleibt in der Sicherung direkt vor diesem Abgleich erhalten:

## Sicherungsorte

places-heading = Sicherungsorte
places-explanation = Alle sicheren Orte, an denen lazymum die Dateien aufbewahrt. Ein USB-Laufwerk wird erkannt, wo immer es angesteckt ist.
places-add-folder = +  Ordner hinzufügen…
places-looking = Sicherungsorte werden gesucht…
places-none = Noch keine Sicherungsorte. Einen Ordner hinzufügen oder ein USB-Laufwerk anstecken.
places-new-folder = Neuer Sicherungsort
places-rename = Umbenennen
places-name = Name:
places-not-available = Gerade nicht erreichbar
places-not-plugged-in = Nicht angesteckt
places-free-space = { $size } frei
places-used-by = Verwendet von { $plans }
places-unused = Noch von keinem Plan verwendet
places-change-folder = Ordner ändern…
places-delete = Löschen
places-delete-used = Pläne sichern noch hierher. Erst aus den Plänen entfernen. Vorhandene Sicherungen bleiben.
places-new-drives = Angesteckt, noch nicht verwendet
places-new-drives-explanation = Laufwerke, die gerade angesteckt sind und noch nicht für Sicherungen verwendet werden.

## Laufwerke

drives-name = Name:
drives-saving = Wird gespeichert…
drives-save = Speichern
drives-use-for-backups = Für Sicherungen verwenden…
drives-not-writable = lazymum kann auf dieses Laufwerk nicht schreiben.
drives-full-copies = Jede Version ist eine vollständige Kopie, deshalb füllt sich dieses Laufwerk schneller.
drives-file-size-limit = Dateien über { $maximum } können nicht gespeichert werden.

## Assistent für neue Pläne

wizard-heading = Neuer Sicherungsplan
wizard-explanation = Ein neuer Ablauf, der die Dateien sicher hält.
wizard-step = Schritt { $number } von 5
wizard-title-source-folders = Was soll gesichert werden?
wizard-title-destinations = Wohin soll die Sicherung?
wizard-title-schedule = Wann soll sie laufen?
wizard-title-versions = Wie viele Versionen sollen bleiben?
wizard-title-summary = Name und Überblick
wizard-add-folder = + Ordner hinzufügen…
wizard-add-place = + Sicherungsort hinzufügen
wizard-add-new-folder = + Neuer Ordner…
wizard-place-subfolder = Ordner darin:
wizard-place-subfolder-hint = der Ort selbst
wizard-new-folder-note = neu, wird mit dem Plan als Sicherungsort gespeichert
wizard-source-folders-explanation = Einen oder mehrere Ordner hinzufügen. Alles darin wird gesichert.
wizard-destinations-explanation = Ein gespeicherter Sicherungsort, etwa ein Ordner, eine verbundene Netzwerkfreigabe oder ein USB-Laufwerk, oder ein neuer Ordner. Die Orte werden unter „Sicherungsorte“ verwaltet.
wizard-keep-the-last = Die letzten
wizard-backups = Sicherungen behalten
wizard-versions-explanation = Ältere werden automatisch gelöscht. Unveränderte Dateien brauchen keinen zusätzlichen Platz.
wizard-versions-example = Beispiel: Bei { $count } wird die älteste Sicherung gelöscht, sobald Sicherung Nummer { $next } fertig ist.
wizard-back = Zurück
wizard-next = Weiter
wizard-creating = Wird erstellt…
wizard-create = Plan erstellen
wizard-when-plugged-in = Wenn das Laufwerk angesteckt wird:
wizard-start-at-once = Sicherung starten
wizard-ask-first = Erst fragen
wizard-manual = Nur wenn ich auf „Jetzt sichern“ klicke
wizard-daily = Jeden Tag um
wizard-weekly = An diesen Tagen:
wizard-at = um
wizard-every = Alle
wizard-hours = Stunden
wizard-schedule-explanation = lazymum erledigt das im Hintergrund, solange es geöffnet ist. Eine verpasste Sicherung läuft beim nächsten Start.
wizard-name = Name des Plans
wizard-summary-backs-up = Sichert
wizard-summary-to = Nach
wizard-summary-when = Wann
wizard-summary-keeps = Behält
wizard-summary-explanation = Dem Plan einen Namen geben und prüfen, ob alles stimmt.
wizard-summary-versions = { $count ->
    [one] die letzte Sicherung
   *[other] die letzten { $count } Sicherungen
}
weekday-monday = Mo
weekday-tuesday = Di
weekday-wednesday = Mi
weekday-thursday = Do
weekday-friday = Fr
weekday-saturday = Sa
weekday-sunday = So

## Plan bearbeiten

editor-heading = { $plan } bearbeiten
editor-explanation = Änderungen gelten ab der nächsten Sicherung.
editor-loading = Wird geladen…
editor-removed-destinations = Ein entfernter Ort behält die Sicherungen, die schon darauf sind. lazymum löscht dort keine alten mehr.
editor-save = Änderungen speichern
editor-saving = Wird gespeichert…
editor-delete = Plan löschen
editor-delete-question = { $plan } löschen? Die bisherigen Sicherungen bleiben, wo sie sind.
editor-delete-confirm = Löschen
editor-deleting = Wird gelöscht…

## Sprache

language-switch = Deutsch. Klicken für Englisch (English).

## Einstellungen

settings-heading = Einstellungen
settings-explanation = Wie sich lazymum selbst verhält.
settings-startup = Starten
settings-starts-with-computer = lazymum mit dem Computer starten
settings-starts-with-computer-explanation = lazymum öffnet sich dann bei der Anmeldung, so laufen geplante Sicherungen und Laufwerke, die Sicherungen starten, ohne dass man es selbst öffnet.
settings-language = Sprache
settings-language-system = Wie der Computer
settings-language-english = English
settings-language-german = Deutsch

## Einen Plan aus einer Sicherung einrichten

adoption-heading = Aus einer Sicherung einrichten
adoption-explanation = Einen Plan verwenden, den ein anderer Computer sichert, damit beide Computer dieselben Dateien haben.
adoption-where = Wo sind die Sicherungen?
adoption-pick-folder = Ordner wählen
adoption-looking = Sicherungen werden gesucht…
adoption-none-found = Hier gibt es keine lazymum-Sicherungen.
adoption-found = Gefundene Pläne
adoption-unnamed-plan = Plan ohne Namen
adoption-newest-backup = Gesichert von { $computer } { $moment }: { $folders }
adoption-unknown-computer = einem anderen Computer
adoption-no-backup-yet = Noch nicht gesichert
adoption-set-up-here = Schon auf diesem Computer
adoption-choose = Hier einrichten
adoption-name = Name
adoption-folders = Ordner auf diesem Computer
adoption-folders-explanation = Wähle, wo jeder Ordner der Sicherung auf diesem Computer liegt. Beim Abgleichen bekommt er den Inhalt der Sicherung.
adoption-folder-not-chosen = noch nicht gewählt
adoption-choose-folder = Wählen
adoption-versions = Aufzubewahrende Versionen
adoption-set-up = Plan einrichten
adoption-setting-up = Wird eingerichtet…
adoption-after = Danach beim Plan auf Abgleichen drücken, um die Dateien hierher zu holen.

## Titelleiste
window-minimize = Minimieren
window-maximize = Maximieren
window-restore = Wiederherstellen
window-close = Schließen
