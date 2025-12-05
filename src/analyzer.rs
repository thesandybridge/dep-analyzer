use crate::models::{ImportAnalysis, ImportType};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use swc_common::{sync::Lrc, SourceMap, FileName};
use swc_ecma_parser::{lexer::Lexer, Parser, StringInput, Syntax, TsSyntax, EsSyntax};
use swc_ecma_ast::{EsVersion, ModuleDecl};
use swc_ecma_visit::{Visit, VisitWith};

pub struct ImportCollector {
    alias_symbol: String,
    package_imports: Vec<String>,
    cross_feature_imports: Vec<String>,
    local_imports: Vec<String>,
}

impl ImportCollector {
    fn new(alias_symbol: String) -> Self {
        Self {
            alias_symbol,
            package_imports: Vec::new(),
            cross_feature_imports: Vec::new(),
            local_imports: Vec::new(),
        }
    }

    fn classify_import(&self, import_path: &str) -> ImportType {
        if !import_path.starts_with('.') && !import_path.starts_with('/') && !import_path.starts_with(&self.alias_symbol) {
            return ImportType::Package;
        }
        if import_path.starts_with(&self.alias_symbol) {
            return ImportType::CrossFeature;
        }
        ImportType::Local
    }
}

impl Visit for ImportCollector {
    fn visit_module_decl(&mut self, decl: &ModuleDecl) {
        match decl {
            ModuleDecl::Import(import) => {
                let import_path = import.src.value.to_string_lossy().to_string();
                match self.classify_import(&import_path) {
                    ImportType::Package => self.package_imports.push(import_path),
                    ImportType::CrossFeature => self.cross_feature_imports.push(import_path),
                    ImportType::Local => self.local_imports.push(import_path),
                }
            }
            ModuleDecl::ExportAll(export) => {
                let import_path = export.src.value.to_string_lossy().to_string();
                match self.classify_import(&import_path) {
                    ImportType::Package => self.package_imports.push(import_path),
                    ImportType::CrossFeature => self.cross_feature_imports.push(import_path),
                    ImportType::Local => self.local_imports.push(import_path),
                }
            }
            ModuleDecl::ExportNamed(export) => {
                if let Some(src) = &export.src {
                    let import_path = src.value.to_string_lossy().to_string();
                    match self.classify_import(&import_path) {
                        ImportType::Package => self.package_imports.push(import_path),
                        ImportType::CrossFeature => self.cross_feature_imports.push(import_path),
                        ImportType::Local => self.local_imports.push(import_path),
                    }
                }
            }
            _ => {}
        }
    }
}

pub struct DependencyAnalyzer {
    target_dir: PathBuf,
    alias_symbol: String,
}

impl DependencyAnalyzer {
    pub fn new(target_dir: PathBuf, alias_symbol: String) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            target_dir: target_dir.canonicalize()?,
            alias_symbol,
        })
    }

    pub fn analyze(&self) -> Result<Vec<ImportAnalysis>, Box<dyn std::error::Error>> {
        let mut results = Vec::new();
        for entry in WalkDir::new(&self.target_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| self.is_valid_file(e.path()))
        {
            match self.analyze_file(entry.path()) {
                Ok(analysis) => results.push(analysis),
                Err(e) => eprintln!("Skipping {}: {}", entry.path().display(), e),
            }
        }
        Ok(results)
    }

    fn analyze_file(&self, file_path: &Path) -> Result<ImportAnalysis, Box<dyn std::error::Error>> {
        let content = fs::read_to_string(file_path)?;
        let cm: Lrc<SourceMap> = Default::default();
        let fm = cm.new_source_file(
            Lrc::new(FileName::Custom(file_path.to_string_lossy().to_string())),
            content,
        );

        let ext = file_path.extension().and_then(|s| s.to_str()).unwrap_or("");
        let syntax = match ext {
            "ts" => Syntax::Typescript(TsSyntax {
                tsx: false,
                decorators: true,
                ..Default::default()
            }),
            "tsx" => Syntax::Typescript(TsSyntax {
                tsx: true,
                decorators: true,
                ..Default::default()
            }),
            "jsx" => Syntax::Es(EsSyntax {
                jsx: true,
                ..Default::default()
            }),
            _ => Syntax::Es(EsSyntax {
                jsx: false,
                ..Default::default()
            }),
        };

        let lexer = Lexer::new(
            syntax,
            EsVersion::latest(),
            StringInput::from(&*fm),
            None,
        );

        let mut parser = Parser::new_from(lexer);
        let module = parser.parse_module().map_err(|e| format!("Parse error in {}: {:?}", file_path.display(), e))?;

        let mut collector = ImportCollector::new(self.alias_symbol.clone());
        module.visit_with(&mut collector);

        collector.package_imports.sort();
        collector.package_imports.dedup();
        collector.cross_feature_imports.sort();
        collector.cross_feature_imports.dedup();
        collector.local_imports.sort();
        collector.local_imports.dedup();

        Ok(ImportAnalysis {
            file_path: file_path.to_path_buf(),
            package_imports: collector.package_imports,
            cross_feature_imports: collector.cross_feature_imports,
            local_imports: collector.local_imports,
        })
    }

    fn is_valid_file(&self, path: &Path) -> bool {
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| matches!(ext, "ts" | "tsx" | "js" | "jsx"))
            .unwrap_or(false)
    }
}
