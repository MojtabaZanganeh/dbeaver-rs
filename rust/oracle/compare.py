"""Build the upstream exporter unchanged, then compare its raw UTF-8 output with Rust.

Run in GitHub Actions. Only the reference harness requires Java and Python.
"""
from itertools import product
from pathlib import Path
import os
import random
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
APP = ROOT / "rust/app"
STREAM = ROOT / "plugins/org.jkiss.dbeaver.data.transfer/src/org/jkiss/dbeaver/tools/transfer/stream"
MODEL = ROOT / "plugins/org.jkiss.dbeaver.model/src/org/jkiss/dbeaver/model"
ORIGINAL = [STREAM / "exporter" / name for name in (
    "DataExporterCSV.java", "StreamExporterAbstract.java", "QuoteStrategy.java", "DataExporterArrayFormat.java"
)] + [MODEL / "DBPIdentifierCase.java"]

# Provide only the external types needed by the original exporter. Unused hooks fail
# on invocation so unexpected dependencies cannot silently supply fabricated values.
DOUBLES = {
    "code.NotNull": "public @interface NotNull {}",
    "dbeaver.DBException": "public class DBException extends Exception { public DBException(String s) { super(s); } }",
    "dbeaver.model.DBPDataKind": "public enum DBPDataKind { STRING, NUMERIC, ARRAY }",
    "dbeaver.model.DBPEvaluationContext": "public enum DBPEvaluationContext { UI }",
    "dbeaver.model.DBConstants": 'public class DBConstants { public static final String NULL_VALUE_LABEL = "[NULL]"; }',
    "dbeaver.model.DBUtils": """public class DBUtils {
        public static boolean isNullValue(Object v) { return v == null; }
        public static <T> T getAdapter(Class<T> t, Object obj) { throw new UnsupportedOperationException(); }
        public static String getObjectFullName(Object obj, Object ctx) { throw new UnsupportedOperationException(); }
    }""",
    "dbeaver.model.runtime.DBRProgressMonitor": "public interface DBRProgressMonitor {}",
    "dbeaver.model.struct.DBSEntity": "public interface DBSEntity {}",
    "dbeaver.model.exec.DBCResultSet": "public interface DBCResultSet {}",
    "dbeaver.model.exec.DBCSession": "public interface DBCSession { org.jkiss.dbeaver.model.runtime.DBRProgressMonitor getProgressMonitor(); }",
    "dbeaver.model.exec.DBExecUtils": "public class DBExecUtils { public static void bindAttributes(Object... a) { throw new UnsupportedOperationException(); } }",
    "dbeaver.model.data.DBDAttributeBinding": """public record DBDAttributeBinding(String name, org.jkiss.dbeaver.model.DBPDataKind kind) {
        public String getName() { return name; }
        public String getLabel() { return name; }
        public Object getParentObject() { return null; }
        public String getDescription() { throw new UnsupportedOperationException(); }
        public org.jkiss.dbeaver.model.DBPDataKind getDataKind() { return kind; }
        public DBDValueHandler getValueHandler() { return new DBDValueHandler(); }
    }""",
    "dbeaver.model.data.DBDValueHandler": """public class DBDValueHandler {
        public String getValueDisplayString(DBDAttributeBinding a, Object v, DBDDisplayFormat f) {
            return v == null ? "" : v.toString();
        }
    }""",
    "dbeaver.model.data.DBDContent": "public interface DBDContent { DBDContentStorage getContents(Object monitor); }",
    "dbeaver.model.data.DBDContentStorage": "public interface DBDContentStorage { java.io.Reader getContentReader(); }",
    "dbeaver.model.data.DBDDisplayFormat": "public enum DBDDisplayFormat { NATIVE }",
    "dbeaver.tools.transfer.DTUtils": "public class DTUtils { public static void closeContents(Object r, Object c) {} }",
    "dbeaver.tools.transfer.stream.IAppendableDataExporter": """public interface IAppendableDataExporter {
        void importData(IStreamDataExporterSite site);
        boolean shouldTruncateOutputFileBeforeExport();
    }""",
    "dbeaver.tools.transfer.stream.IStreamDataExporter": """import org.jkiss.dbeaver.DBException;
        import org.jkiss.dbeaver.model.exec.*;
        import org.jkiss.dbeaver.model.runtime.DBRProgressMonitor;
        import java.io.IOException;
        public interface IStreamDataExporter {
            void init(IStreamDataExporterSite site) throws DBException;
            void exportHeader(DBCSession session) throws DBException, IOException;
            void exportRow(DBCSession session, DBCResultSet result, Object[] row) throws DBException, IOException;
            void exportFooter(DBRProgressMonitor monitor);
            void dispose() throws IOException;
        }""",
    "dbeaver.tools.transfer.stream.IStreamDataExporterSite": """import org.jkiss.dbeaver.model.data.*;
        public interface IStreamDataExporterSite {
            java.io.PrintWriter getWriter();
            java.util.Map<String, Object> getProperties();
            DBDAttributeBinding[] getAttributes();
            default DBDDisplayFormat getExportFormat() { return DBDDisplayFormat.NATIVE; }
            default Object getSource() { throw new UnsupportedOperationException(); }
            default java.io.OutputStream getOutputStream() { throw new UnsupportedOperationException(); }
            default java.nio.file.Path getOutputFile() { throw new UnsupportedOperationException(); }
            default void writeBinaryData(DBDContentStorage storage) { throw new UnsupportedOperationException(); }
        }""",
    "dbeaver.tools.transfer.stream.StreamTransferUtils": r'''public class StreamTransferUtils {
        public static String getDelimiterString(java.util.Map<String, Object> p, String k) {
            String value = (String) p.get(k);
            return value == null || value.isEmpty() ? "," : value.replace("\\t", "\t").replace("\\n", "\n").replace("\\r", "\r");
        }
    }''',
    "dbeaver.utils.ContentUtils": "public class ContentUtils { public static boolean isTextContent(Object c) { return true; } }",
    "dbeaver.utils.GeneralUtils": "public class GeneralUtils { public static String getDefaultLineSeparator() { return System.lineSeparator(); } }",
    "utils.IOUtils": """public class IOUtils {
        public static String readToString(java.io.Reader reader) throws java.io.IOException {
            var writer = new java.io.StringWriter(); reader.transferTo(writer); return writer.toString();
        }
    }""",
    "utils.CommonUtils": """public class CommonUtils {
        public static String toString(Object v) { return toString(v, ""); }
        public static String toString(Object v, String def) { return java.util.Objects.toString(v, def); }
        public static boolean equalObjects(Object a, Object b) { return java.util.Objects.equals(a, b); }
        public static boolean isEmpty(String s) { return s == null || s.isEmpty(); }
        public static boolean isNotEmpty(String s) { return !isEmpty(s); }
        public static boolean toBoolean(Object v) { return Boolean.parseBoolean(toString(v)); }
        public static boolean getBoolean(Object v, boolean def) { return v == null ? def : toBoolean(v); }
        public static <E extends Enum<E>> E valueOf(Class<E> type, String s, E def) {
            for (E e : type.getEnumConstants()) if (e.name().equals(s)) return e;
            return def;
        }
        public static String capitalizeWord(String s) { throw new UnsupportedOperationException(); }
    }""",
}

HARNESS = """import org.jkiss.code.NotNull;
import org.jkiss.dbeaver.DBException;
import org.jkiss.dbeaver.model.DBPDataKind;
import org.jkiss.dbeaver.model.data.DBDAttributeBinding;
import org.jkiss.dbeaver.model.data.DBDContent;
import org.jkiss.dbeaver.model.exec.DBCSession;
import org.jkiss.dbeaver.tools.transfer.stream.IStreamDataExporterSite;
import org.jkiss.dbeaver.tools.transfer.stream.exporter.DataExporterCSV;

import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.OutputStreamWriter;
import java.io.PrintWriter;
import java.io.StringReader;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

public final class CsvReference {
    public static void main(@NotNull String[] args) throws Exception {
        String[] settings = { "delimiter", "rowDelimiter", "quoteChar", "quoteNever", "quoteAlways",
            "escapeFormulas", "nullString", "lineFeedEscapeString", "headerQuoting", "headerCase", "header", "formatArray" };
        var properties = new HashMap<String, Object>();
        for (int i = 0; i < settings.length; i++) properties.put(settings[i], args[i]);
        int count = (args.length - settings.length) / 2;
        DBDAttributeBinding[] columns = new DBDAttributeBinding[count];
        Object[] row = new Object[count];
        for (int i = 0; i < count; i++) {
            String token = args[settings.length + count + i];
            String value = token.substring(1);
            DBPDataKind kind = switch (token.charAt(0)) {
                case 'a' -> DBPDataKind.ARRAY;
                case 'n' -> DBPDataKind.NUMERIC;
                default -> DBPDataKind.STRING;
            };
            columns[i] = new DBDAttributeBinding(args[settings.length + i], kind);
            row[i] = switch (token.charAt(0)) {
                case 'z' -> null;
                case 'c' -> (DBDContent) monitor -> () -> new StringReader(value);
                case 'n' -> Long.valueOf(value);
                default -> value;
            };
        }
        try (var output = new PrintWriter(new OutputStreamWriter(new FileOutputStream(FileDescriptor.out), StandardCharsets.UTF_8))) {
            IStreamDataExporterSite site = new IStreamDataExporterSite() {
                public PrintWriter getWriter() { return output; }
                public Map<String, Object> getProperties() { return properties; }
                public DBDAttributeBinding[] getAttributes() { return columns; }
            };
            var exporter = new DataExporterCSV();
            DBCSession session = () -> null;
            try {
                exporter.init(site);
                exporter.exportHeader(session);
                exporter.exportRow(session, null, row);
                exporter.exportFooter(null);
                exporter.dispose();
            } catch (DBException ex) {
                output.write("DBException: " + ex.getMessage());
            }
            if (output.checkError()) throw new java.io.IOException("Reference write failed");
        }
    }
}
"""


def make_reference(folder):
    license_text = (ROOT / "docs/license_header.txt").read_text(encoding="utf8").replace("$" + "{current-year}", "2026")
    sources = list(ORIGINAL)
    for name, source in DOUBLES.items():
        package, cls = name.rsplit(".", 1)
        path = folder / (cls + ".java")
        path.write_text(f"{license_text}\npackage org.jkiss.{package};\n{source}\n", encoding="utf8")
        sources.append(path)
    harness = folder / "CsvReference.java"
    harness.write_text(license_text + "\n" + HARNESS, encoding="utf8")
    subprocess.run(["javac", "-encoding", "UTF-8", "-d", folder, *sources, harness], check=True)
    return ["java", "-XX:-UsePerfData", "-Dfile.encoding=UTF-8", "-cp", folder, "CsvReference"]


def fixture(fields, labels=None, **updates):
    settings = dict(delimiter=",", row_delimiter="\n", quote='"', never="false", strategy="disabled",
                    formulas="true", marker="", line_break="", header_quotes="always", case="upper",
                    header="top", array="{ }")
    assert updates.keys() <= settings.keys()
    settings.update(updates)
    labels = labels or [f"col {idx}" for idx in range(len(fields))]
    assert len(labels) == len(fields)
    return [*settings.values(), *labels, *fields]


def cases():
    for delim, quote in [(",", '"'), (";", "~"), (",;", '"'), ("|", "%%"), ("\\t", '"')]:
        for kind in ("t", "c"):
            yield fixture([kind + v for v in ["", " a ", "a" + delim + "b", "a" + quote + "b", "123",
                                               "a\nb", "\nx\n", "a\rb", "a\r\nb", "سلام", "😀"]],
                          delimiter=delim, quote=quote)
    for strategy, mode in product(["strings", "disabled", "all", "all but numbers", "all including nulls"],
                                  ["always", "never", "when necessary"]):
        yield fixture(["t۱۲۳", "t001", "n-42", "z", "t", "n9223372036854775807", "t+42"],
                      ["normal", "A,B", 'A"B', "\na", "", "=test", "نام"],
                      strategy=strategy, header_quotes=mode)
    for enabled in ["true", "false"]:
        yield fixture(["t" + first + 'sum("a")' for first in "=+-@\t\r\n＝＋－＠"], formulas=enabled)
    for position in ["none", "top", "both", "bottom"]:
        yield fixture(["tHi", "t\na\nb\r\nc", "z"], marker="NULL", header=position,
                      line_break="\\t", row_delimiter="\\r\\n", case="lower")
    yield fixture(["t,\"x", "z", "t"], never="true", header_quotes="always")
    yield fixture(["tx"], delimiter="~~", quote="~")
    yield fixture(["tx"], delimiter=";", quote=";")
    yield fixture(['a {1,{2},"{3}"} ', 'a[1,"a[b]",3]'], array="[ ]")
    yield fixture(["t\r\nencoded\nline"], line_break="<$0>")
    rng = random.Random(2631)
    for _ in range(14):
        values = ["t" + "".join(rng.choices('¹۰4aب,~"😀\n\r\t〒＋=@', k=rng.randrange(24))) for _ in range(8)]
        yield fixture(values, case="as is", strategy=rng.choice(["strings", "disabled", "all"]))


def capture(command, args):
    return subprocess.run([*command, *args], check=True, stdout=subprocess.PIPE, timeout=10).stdout


def main():
    fixtures = list(cases())
    with tempfile.TemporaryDirectory() as scratch:
        java = make_reference(Path(scratch))
        original = [capture(java, args) for args in fixtures]
        for idx, args in enumerate(fixtures):
            if original[idx] != capture(java, args):
                raise RuntimeError(f"Non-deterministic Java reference on case {idx}")
        cargo = ["cargo", "build", "-p", "csv-export", "--example", "compare"]
        if (APP / "Cargo.lock").exists():
            cargo.append("--locked")
        subprocess.run(cargo, cwd=APP, check=True)
        target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
        binary = APP / target / "debug/examples" / ("compare.exe" if os.name == "nt" else "compare")
        for idx, args in enumerate(fixtures):
            actual = capture([binary], args)
            if actual != original[idx]:
                raise AssertionError(f"Case {idx}: {args!r}\nJava {original[idx]!r}\nRust {actual!r}")
        print(f"{len(fixtures)} CSV cases matched byte-for-byte against two original exporter runs each.")


if __name__ == "__main__":
    main()
