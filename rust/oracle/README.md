# CSV comparison

The hosted test invokes `python rust/oracle/compare.py` with Python 3, JDK 21 or later and Cargo. The desktop program only uses the Rust crate. No Java sidecar is installed with it.

The reference is DBeaver CE 26.3.1 at `52a24547d728bea1eb6848795e796ed872a526f1`. The script compiles these files directly from the checkout, without rewriting the source.

- DataExporterCSV.java and StreamExporterAbstract.java
- QuoteStrategy.java and DataExporterArrayFormat.java
- DBPIdentifierCase.java

The exporter requires an instance with a configured site. Its methods cannot be exercised by a static Java method detector alone. A temporary Java harness initializes a site, calls the original header, row and footer methods, and then disposes the exporter. The script invokes the original twice for each of 50 synthetic cases and fails on any unstable result. The Rust adapter receives the same inputs. The comparison checks exact UTF-8 bytes, including newlines and two separator conflict errors. No output normalization or tolerance is applied.

The fixtures cover quotes, spaces, line-feed substitution, empty strings, NULL markers, wide integer values, array delimiters, header position and case, independent header quoting, Persian digits, emoji, formula escaping and plain versus text-content values. Fourteen cases use seeded generated text. The Rust integration tests also exercise write and flush failures.

## Limits

The comparison uses temporary doubles for the OSGi site, data bindings, utility methods and driver formatting. It passes resolved column labels and already formatted text. It cannot establish parity for catalog descriptions, nested column naming, driver-specific display formats, loading an existing export, binary encoders, resource cleanup, all Unicode versions or GUI interactions. The SQLite adapter supplies hexadecimal BLOB bytes. The writer reports I/O failures directly. The desktop defaults use LF row endings and uppercase quoted labels.

A passing comparison only covers the scenarios it executes. Full DBeaver integration tests, a reviewed Rust migration gate and desktop replay remain separate work.
