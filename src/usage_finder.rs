use crate::models::ImportAnalysis;
use globset::Glob;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug)]
pub struct UsageResult {
    pub file_path: PathBuf,
    pub matching_imports: Vec<String>,
}

pub fn find_external_usage(
    results: &[ImportAnalysis],
    pattern: &str,
    verbose: bool,
) -> Result<Vec<UsageResult>, Box<dyn std::error::Error>> {
    // Build glob matcher from pattern
    let glob = Glob::new(pattern)?;
    let matcher = glob.compile_matcher();

    // Extract the base directory path from the pattern for exclusion
    // e.g., "~Meetings/components/details/*" -> "meetings/components/details"
    let exclude_base = extract_exclude_base(pattern);

    if verbose {
        eprintln!("Pattern: {}", pattern);
        if let Some(ref base) = exclude_base {
            eprintln!("Excluding files in: {}", base);
        }
        eprintln!("Analyzing {} files...", results.len());
    }

    let mut usage_map: HashMap<PathBuf, Vec<String>> = HashMap::new();
    let mut total_imports_checked = 0;
    let mut excluded_files = 0;

    for analysis in results {
        // Check if this file should be excluded (it's within the pattern's base directory)
        if let Some(ref base) = exclude_base {
            let file_path_str = analysis.file_path.to_string_lossy().to_lowercase();
            if file_path_str.contains(&base.to_lowercase()) {
                if verbose {
                    eprintln!("  Excluding file: {} (internal to pattern)", analysis.file_path.display());
                }
                excluded_files += 1;
                continue;
            }
        }

        // Check all imports (package, cross-feature, and local)
        let all_imports: Vec<&String> = analysis
            .package_imports
            .iter()
            .chain(analysis.cross_feature_imports.iter())
            .chain(analysis.local_imports.iter())
            .collect();

        total_imports_checked += all_imports.len();

        let mut matching_imports = Vec::new();

        for import in all_imports {
            if verbose {
                eprintln!("  Checking import: {}", import);
            }
            if matcher.is_match(import) {
                if verbose {
                    eprintln!("    ✓ MATCH!");
                }
                matching_imports.push(import.clone());
            }
        }

        if !matching_imports.is_empty() {
            usage_map.insert(analysis.file_path.clone(), matching_imports);
        }
    }

    if verbose {
        eprintln!("\nTotal imports checked: {}", total_imports_checked);
        eprintln!("Files excluded (internal): {}", excluded_files);
        eprintln!("Files with matches: {}", usage_map.len());
    }

    // Convert to sorted results
    let mut results: Vec<UsageResult> = usage_map
        .into_iter()
        .map(|(file_path, matching_imports)| UsageResult {
            file_path,
            matching_imports,
        })
        .collect();

    // Sort by file path for consistent output
    results.sort_by(|a, b| a.file_path.cmp(&b.file_path));

    Ok(results)
}

/// Extract the base directory path from a pattern for exclusion
/// Strips alias symbols and glob patterns to get the directory path
/// e.g., "~Meetings/components/details/*" -> "meetings/components/details"
/// e.g., "~/legacy/**/*" -> "legacy"
/// e.g., "@/utils/*" -> "utils"
fn extract_exclude_base(pattern: &str) -> Option<String> {
    // Find the first glob character
    let glob_chars = ['*', '?', '[', '{'];
    let first_glob_pos = pattern.chars().position(|c| glob_chars.contains(&c));

    // Get the substring before the first glob character (or the whole string if no glob)
    let base = if let Some(pos) = first_glob_pos {
        &pattern[..pos]
    } else {
        pattern
    };

    // Remove leading alias symbols: ~, ~/, @, @/, etc.
    let base = base.trim_start_matches(|c| c == '~' || c == '@' || c == '/');

    // Remove trailing slashes
    let base = base.trim_end_matches('/');

    if base.is_empty() {
        None
    } else {
        Some(base.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_exclude_base() {
        assert_eq!(
            extract_exclude_base("~Meetings/components/details/*"),
            Some("Meetings/components/details".to_string())
        );
        assert_eq!(
            extract_exclude_base("~/Meetings/components/details/*"),
            Some("Meetings/components/details".to_string())
        );
        assert_eq!(
            extract_exclude_base("~legacy/**/*"),
            Some("legacy".to_string())
        );
        assert_eq!(
            extract_exclude_base("@/utils/*"),
            Some("utils".to_string())
        );
        assert_eq!(
            extract_exclude_base("@utils/helpers/*"),
            Some("utils/helpers".to_string())
        );
    }
}
