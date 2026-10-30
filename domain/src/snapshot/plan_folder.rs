//! Naming a plan's folder on a destination after the plan, safe on Windows, FAT and exFAT.

use crate::absolute_path::AbsolutePath;
use crate::name::Name;
use crate::relative_path::RelativePath;
use crate::snapshot::single_folder;
use crate::snapshot::snapshot_folder::BACKUP_FOLDER_NAME;

/// File in a plan folder that holds the plan's id, so the folder is found whatever its name.
pub const PLAN_MARKER_FILE_NAME: &str = ".lazymum-plan";

/// Bytes kept of the plan name, leaving room for a number below every file system's limit of 255.
const MAXIMUM_FOLDER_NAME_BYTES: usize = 120;

/// Characters Windows doesn't allow in file names.
const INVALID_CHARACTERS: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// Names Windows reserves for devices, with or without an extension.
const RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// The folder holding the plan folders of all plans: `<destination>/lazymum`.
pub fn backups_folder(destination_root: &AbsolutePath) -> AbsolutePath {
    destination_root.join(&single_folder(BACKUP_FOLDER_NAME))
}

/// The folder a picked folder stands for: itself, or the folder above when the user picked its `lazymum` folder.
pub fn place_folder_of(picked: &AbsolutePath) -> AbsolutePath {
    let path = picked.as_path();
    match (path.file_name(), path.parent()) {
        (Some(name), Some(parent)) if name == BACKUP_FOLDER_NAME => {
            AbsolutePath::new(parent).expect("the folder above an absolute path is absolute")
        }
        _ => picked.clone(),
    }
}

/// The marker file inside a plan folder.
pub fn marker_file(plan_folder: &AbsolutePath) -> AbsolutePath {
    plan_folder.join(&single_folder(PLAN_MARKER_FILE_NAME))
}

/// The folder name for a plan that is not among `taken_names`, numbered " 2", " 3"… if needed.
///
/// Names are compared ignoring case, because Windows and macOS do.
pub fn plan_folder_name(plan_name: &Name, taken_names: &[String]) -> RelativePath {
    single_folder(&free_folder_name(plan_name.as_str(), taken_names))
}

/// `text` made safe as a folder name and numbered " 2", " 3"… while it is among `taken_names`.
pub(crate) fn free_folder_name(text: &str, taken_names: &[String]) -> String {
    let base = safe_folder_name(text);
    let taken: Vec<String> = taken_names.iter().map(|name| name.to_lowercase()).collect();
    let is_free = |candidate: &String| !taken.contains(&candidate.to_lowercase());
    std::iter::once(base.clone())
        .chain((2..).map(|number| format!("{base} {number}")))
        .find(is_free)
        .unwrap_or(base)
}

/// `text` with everything Windows, FAT and exFAT refuse in a folder name replaced.
pub(crate) fn safe_folder_name(plan_name: &str) -> String {
    let mut name: String = plan_name
        .chars()
        .map(|character| {
            if character.is_control() || INVALID_CHARACTERS.contains(&character) {
                '_'
            } else {
                character
            }
        })
        .collect();
    // A leading dot hides the folder on Linux and makes "." or ".." possible.
    if name.starts_with('.') {
        name.replace_range(..1, "_");
    }
    truncate_to_bytes(&mut name, MAXIMUM_FOLDER_NAME_BYTES);
    let name = name.trim_end_matches(['.', ' ']);
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    if name.is_empty() {
        "_".to_string()
    } else if RESERVED_NAMES.contains(&stem.to_uppercase().as_str()) {
        format!("_{name}")
    } else {
        name.to_string()
    }
}

fn truncate_to_bytes(text: &mut String, maximum_bytes: usize) {
    if text.len() <= maximum_bytes {
        return;
    }
    let mut end = maximum_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;
    use crate::test_support::absolute_path;

    #[test_case("/mnt/nas", "/mnt/nas" ; "the place itself")]
    #[test_case("/mnt/nas/lazymum", "/mnt/nas" ; "the backups folder inside it")]
    #[test_case("/mnt/nas/photos", "/mnt/nas/photos" ; "any other folder")]
    fn should_tell_the_place_a_picked_folder_stands_for(picked: &str, expected: &str) {
        assert_eq!(
            place_folder_of(&absolute_path(picked)),
            absolute_path(expected)
        );
    }

    fn folder_name(plan_name: &str, taken_names: &[&str]) -> String {
        let taken: Vec<String> = taken_names.iter().map(|name| name.to_string()).collect();
        plan_folder_name(&Name::new(plan_name).unwrap(), &taken)
            .components()
            .collect()
    }

    #[test_case("Family photos", "Family photos" ; "a plain name unchanged")]
    #[test_case("Work: 2026/Q1", "Work_ 2026_Q1" ; "characters windows forbids")]
    #[test_case("a<b>c\"d|e?f*g\\h", "a_b_c_d_e_f_g_h" ; "every forbidden character")]
    #[test_case("tab\there", "tab_here" ; "control characters")]
    #[test_case("Photos...", "Photos" ; "trailing dots")]
    #[test_case(".hidden", "_hidden" ; "a leading dot")]
    #[test_case("..", "_" ; "dots only")]
    #[test_case("CON", "_CON" ; "a reserved device name")]
    #[test_case("con.txt", "_con.txt" ; "a reserved name in any case with an extension")]
    #[test_case("LPT9", "_LPT9" ; "a reserved printer port")]
    #[test_case("Console", "Console" ; "a name that only starts like a reserved one")]
    #[test_case("Fotos für Oma", "Fotos für Oma" ; "letters beyond ascii")]
    fn should_make_the_plan_name_safe_as_a_folder_name(plan_name: &str, expected: &str) {
        assert_eq!(folder_name(plan_name, &[]), expected);
    }

    #[test]
    fn should_keep_the_marker_inside_the_plan_folder_below_the_backups_folder() {
        let plan_folder = backups_folder(&absolute_path("/mnt/nas")).join(&single_folder("Photos"));

        assert_eq!(
            marker_file(&plan_folder),
            absolute_path("/mnt/nas/lazymum/Photos/.lazymum-plan")
        );
    }

    #[test]
    fn should_shorten_long_names_without_splitting_a_character() {
        let plan_name = "ü".repeat(100);

        let name = folder_name(&plan_name, &[]);

        assert_eq!(name, "ü".repeat(MAXIMUM_FOLDER_NAME_BYTES / 2));
    }

    #[test]
    fn should_trim_trailing_spaces_left_by_shortening() {
        // 59 two-byte letters and a space fill 119 bytes, the next letter doesn't fit.
        let plan_name = format!("{} üü", "ü".repeat(59));

        let name = folder_name(&plan_name, &[]);

        assert_eq!(name, "ü".repeat(59));
    }

    #[test_case(&["Photos"], "Photos 2" ; "the plain name taken")]
    #[test_case(&["photos"], "Photos 2" ; "taken in another case")]
    #[test_case(&["Photos", "Photos 2", "PHOTOS 3"], "Photos 4" ; "the first free number")]
    #[test_case(&["Music", "Photos 2"], "Photos" ; "other names taken")]
    fn should_number_the_name_when_a_folder_with_it_belongs_to_something_else(
        taken_names: &[&str],
        expected: &str,
    ) {
        assert_eq!(folder_name("Photos", taken_names), expected);
    }
}
