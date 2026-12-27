const vscode = require("vscode");
const fs = require("fs");
const path = require("path");
const { Client } = require("./client.js");

const LOOM = { language: "loom", scheme: "file" };
const RESTARTS = 3;

let client;
let mistakes;
let output;
let restarts = 0;
let stopping = false;

function find() {
    const given = vscode.workspace.getConfiguration("loom").get("server");
    const name = process.platform === "win32" ? "loom-server.exe" : "loom-server";
    const folders = (vscode.workspace.workspaceFolders ?? []).map(folder => folder.uri.fsPath);
    const places = given
        ? [given, ...folders.map(folder => path.join(folder, given))].filter(path.isAbsolute)
        : [path.join(__dirname, name), ...folders.map(folder => path.join(folder, "target", "release", name))];
    return places.find(place => fs.existsSync(place));
}

function range(given) {
    return new vscode.Range(given.start.line, given.start.character, given.end.line, given.end.character);
}

function onNotice(method, params) {
    if (method !== "textDocument/publishDiagnostics") {
        return;
    }
    const shown = params.diagnostics.map(given => {
        const severity = given.severity === 2 ? vscode.DiagnosticSeverity.Warning : vscode.DiagnosticSeverity.Error;
        const shown = new vscode.Diagnostic(range(given.range), given.message, severity);
        shown.source = given.source;
        shown.relatedInformation = given.relatedInformation?.map(({ location, message }) => {
            const there = new vscode.Location(vscode.Uri.parse(location.uri), range(location.range));
            return new vscode.DiagnosticRelatedInformation(there, message);
        });
        return shown;
    });
    mistakes.set(vscode.Uri.parse(params.uri), shown);
}

function start() {
    const command = find();
    if (!command) {
        output.appendLine("loom-server wasn't found, so pages are only colored. Set loom.server to its path.");
        return;
    }
    output.appendLine(`Running ${command}`);
    const own = new Client(command, onNotice, error => {
        if (client !== own || stopping) {
            return;
        }
        client = undefined;
        mistakes.clear();
        output.appendLine(`loom-server ended${error ? `: ${error.message}` : ""}`);
        if (restarts++ < RESTARTS) {
            start();
        }
    });
    client = own;
    own.ask("initialize", { processId: process.pid, capabilities: {}, rootUri: null });
    own.tell("initialized", {});
    vscode.workspace.textDocuments.forEach(opened);
}

function isLoom(document) {
    return vscode.languages.match(LOOM, document) > 0;
}

function opened(document) {
    if (isLoom(document)) {
        const textDocument = {
            uri: document.uri.toString(), languageId: "loom", version: document.version, text: document.getText()
        };
        client?.tell("textDocument/didOpen", { textDocument });
    }
}

function changed({ document }) {
    if (isLoom(document)) {
        const textDocument = { uri: document.uri.toString(), version: document.version };
        client?.tell("textDocument/didChange", { textDocument, contentChanges: [{ text: document.getText() }] });
    }
}

function closed(document) {
    if (isLoom(document)) {
        client?.tell("textDocument/didClose", { textDocument: { uri: document.uri.toString() } });
    }
}

function ask(method, document, position) {
    const { line, character } = position;
    const params = { textDocument: { uri: document.uri.toString() }, position: { line, character } };
    return client?.ask(method, params) ?? null;
}

async function complete(document, position) {
    const items = await ask("textDocument/completion", document, position) ?? [];
    return items.map(given => {
        const item = new vscode.CompletionItem({ label: given.label, description: "" }, given.kind - 1);
        item.detail = given.detail;
        item.documentation = given.documentation;
        item.sortText = given.sortText;
        item.filterText = given.filterText;
        item.insertText = given.textEdit.newText;
        item.range = range(given.textEdit.range);
        return item;
    });
}

async function explain(document, position) {
    const given = await ask("textDocument/hover", document, position);
    return given && new vscode.Hover(new vscode.MarkdownString(given.contents.value), range(given.range));
}

async function define(document, position) {
    const given = await ask("textDocument/definition", document, position);
    return given && new vscode.Location(vscode.Uri.parse(given.uri), range(given.range));
}

async function restart() {
    const old = client;
    client = undefined;
    mistakes.clear();
    restarts = 0;
    await old?.stop();
    start();
}

function configured(event) {
    if (event.affectsConfiguration("loom.server")) {
        restart();
    }
}

function watched() {
    client?.tell("workspace/didChangeWatchedFiles", { changes: [] });
}

function activate(context) {
    output = vscode.window.createOutputChannel("Loom");
    mistakes = vscode.languages.createDiagnosticCollection("loom");
    const watcher = vscode.workspace.createFileSystemWatcher("**/{*.loom,*.csproj,loom.json}");
    context.subscriptions.push(
        output,
        mistakes,
        watcher,
        watcher.onDidChange(watched),
        watcher.onDidCreate(watched),
        watcher.onDidDelete(watched),
        vscode.workspace.onDidOpenTextDocument(opened),
        vscode.workspace.onDidChangeTextDocument(changed),
        vscode.workspace.onDidCloseTextDocument(closed),
        vscode.workspace.onDidChangeConfiguration(configured),
        vscode.languages.registerCompletionItemProvider(LOOM, { provideCompletionItems: complete }, ".", "$", "\"", "("),
        vscode.languages.registerHoverProvider(LOOM, { provideHover: explain }),
        vscode.languages.registerDefinitionProvider(LOOM, { provideDefinition: define })
    );
    if (vscode.workspace.isTrusted) {
        start();
    } else {
        context.subscriptions.push(vscode.workspace.onDidGrantWorkspaceTrust(start));
    }
}

async function deactivate() {
    stopping = true;
    await client?.stop();
}

module.exports = { activate, deactivate };
