//! Starting with Windows: one value under the owner's own "Run" key, the same one that Task Manager's Startup page shows.
//! Always this program and nothing else. The uninstaller removes a value of this name.
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
    },
};

/// Given to a start by Windows, so that only the companion shows up and not the whole window.
pub const QUIETLY: &str = "--startup";
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

fn command(program: &str) -> Vec<u16> {
    format!("\"{program}\" {QUIETLY}").encode_utf16().chain([0]).collect()
}

pub fn set(on: bool) -> Result<(), String> {
    // A test with a folder of its own must not change what the owner's Windows starts.
    if std::env::var_os("JARVIS_DATA_DIR").is_some() {
        return Ok(());
    }
    let done = if on {
        let program = std::env::current_exe().map_err(|e| format!("I couldn't find my own program: {e}"))?;
        let words = command(&program.to_string_lossy());
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("JARVIS"), REG_SZ.0, Some(words.as_ptr().cast()), (words.len() * 2) as u32) }
    } else {
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("JARVIS")) } {
            // It was never there, which is what was asked for.
            ERROR_FILE_NOT_FOUND => return Ok(()),
            other => other,
        }
    };
    done.ok().map_err(|e| format!("Windows would not change what starts with it: {}", e.message()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_path_with_spaces_stays_one_program() {
        let words = super::command(r"C:\Users\Some One\JARVIS\jarvis.exe");
        assert_eq!(String::from_utf16(&words).unwrap(), "\"C:\\Users\\Some One\\JARVIS\\jarvis.exe\" --startup\0");
    }
}
