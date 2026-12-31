# DBeaver RS

[راهنمای فارسی](README.fa.md)

An independent, in-progress Rust rewrite of DBeaver Community Edition. The
application logic is Rust, the interface is Leptos compiled to WebAssembly, and
Tauri hosts the desktop window. Styles are CSS. The original Eclipse/Java source
remains in this fork as the migration reference; it is not the Rust app's runtime.
Tauri uses the system WebView and the SQLite adapter embeds SQLite's C engine.

The requested end state is full CE coverage. **The current application is an early
workbench, not a complete DBeaver replacement.** A successful build does not prove
feature parity or absence of bugs.

## Available workbench

- English and Persian, RTL navigation, LTR SQL and identifiers, dark/light themes,
  and a bundled Vazirmatn font with no font service request.
- SQLite demo, read-only file opening, creating a new database, and explicit
  writable opening with manual commit/rollback and pending-work exit prompts.
- SQL editor tabs, Ctrl+Enter execution, Unicode selection, SQL highlighting,
  native UTF-8 `.sql` open/save dialogs, and unsaved-script prompts.
- Table/view navigation and column, index and foreign-key details for SQLite and
  PostgreSQL. SQLite displays its stored DDL; PostgreSQL displays server-generated
  index and foreign-key definitions without inventing a CREATE TABLE statement.
- Typed result cells, exact large integer/decimal strings, local column sorting,
  filtering, pagination, a selected-row inspector and CSV export.
- A native PostgreSQL adapter and connection dialog for read-only queries in the
  current schema. It uses verified TLS by default; an explicit unencrypted option
  accepts numeric loopback addresses only. Each operation uses a fresh connection,
  so session state and manual PostgreSQL transactions are not supported yet.

Execution accepts one statement at a time. Previews stop at 1,000 rows and reject
results over an 8 MiB content budget; truncation is visible and cannot be exported
as a complete CSV. Sorting and filtering operate on loaded rows. SQL scripts are
limited to 1 MiB. The app currently supports one active database connection.

Other DBeaver drivers, persistent connection profiles, an editable data grid, ER
diagrams, data migration and most database administration tools remain to be
implemented and verified. PostgreSQL structure details require server version 15
or later; hosted integration coverage currently uses version 17. Identity options
are not modeled separately. INCLUDE columns, NULLS ordering, deferrability and
other constraint details remain available in the server's complete definitions.
The 8 MiB limit is a content budget, not a strict process-memory cap: the PostgreSQL
driver can allocate a protocol row or one small fetch batch before it is checked.

## Validation status

The last verified published build is commit `56f5ca1`:
[Actions run 52936368030](https://github.com/MojtabaZanganeh/dbeaver-rs/actions/runs/52936368030).
All five jobs passed, including live PostgreSQL model tests, real WebView2 checks,
the Windows portable build and its installer. That build includes SQL file
handling, exact column sorting, Vazirmatn and SQLite structure browsing. The
PostgreSQL structure dialog, Persian identifier font correction and real
PostgreSQL connection through the desktop UI are pending a new hosted run.

The workflow at [rust-rewrite.yml](../.github/workflows/rust-rewrite.yml) defines:

1. Rust formatting, Clippy and model tests.
2. A PostgreSQL service job with live tests for read-only behavior, precise values,
   metadata, limits, query timeout, cancellation and connection recovery.
3. A selected CSV exporter comparison against recorded original Java behavior.
   This is a narrow comparison, not equivalence testing of all DBeaver.
4. A Windows desktop build, native file/transaction smoke checks, and real WebView2
   UI checks that capture English/Persian dark/light screenshots.
5. Separate portable and NSIS installer artifacts. Browser debugging is enabled
   only in the disposable CI automation host, not the production artifact.

Application compilation, tests and packaging run on GitHub Actions. No additional
local compiler/SDK installation is required for this workflow. Local checks are
limited to formatting and automation-script syntax.

## Source map

- `app/crates/workbench-types`: shared result and structure models and exact cell ordering.
- `app/crates/workbench-core`: headless SQLite execution, transactions and metadata.
- `app/crates/workbench-postgres`: native PostgreSQL connection and query adapter.
- `app/crates/csv-export`: streaming CSV formatting.
- `app/crates/workbench-ui`: Leptos interface and bilingual labels.
- `app/src-tauri`: desktop commands, dialogs, connection switching and atomic exports.
- `ci`: hosted desktop automation; `oracle`: selected original-behavior comparison.

The font's license is [OFL.txt](app/fonts/OFL.txt). Application source uses Apache-2.0;
upstream and dependency licenses continue to apply.
