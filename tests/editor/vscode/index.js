const vscode = require("vscode");
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const folder = process.env.LOOM_PAGES;
const report = process.env.LOOM_REPORT;

async function until(what, test) {
    for (let i = 0; i < 100; i++) {
        const result = await test();
        if (result) {
            return result;
        }
        await new Promise(next => setTimeout(next, 100));
    }
    throw new Error(`${what} didn't happen`);
}

async function run() {
    const lines = [];
    try {
        const page = vscode.Uri.file(path.join(folder, "Views", "Notifications.loom"));
        const document = await vscode.workspace.openTextDocument(page);
        const editor = await vscode.window.showTextDocument(document);
        assert.equal(document.languageId, "loom");
        const at = document.positionAt(document.getText().indexOf("SettingsCheckBox(") + 3);

        const explained = await until("hover", async () => {
            const hovers = await vscode.commands.executeCommand("vscode.executeHoverProvider", page, at);
            return hovers.map(hover => hover.contents.map(c => c.value).join()).find(text => text.includes("component"));
        });
        lines.push(`hover: ${explained.split("\n")[1]}`);
        const [place] = await vscode.commands.executeCommand("vscode.executeDefinitionProvider", page, at);
        assert.ok(place.uri.fsPath.endsWith("unigram.prelude.loom"));
        lines.push(`definition: ${path.basename(place.uri.fsPath)}:${place.range.start.line + 1}`);
        assert.deepEqual(vscode.languages.getDiagnostics(page), []);

        const end = document.positionAt(document.getText().trimEnd().lastIndexOf("}"));
        await editor.edit(edit => edit.insert(end, "Text(l10n(\"\")).pad\n"));
        await editor.edit(edit => edit.insert(new vscode.Position(1, 0), "let broken = = 1\n"));
        const mistakes = await until("a mistake", () => {
            const found = vscode.languages.getDiagnostics(page);
            return found.some(mistake => mistake.range.start.line === 1) && found;
        });
        lines.push(`mistake: ${mistakes[0].range.start.line + 1}: ${mistakes[0].message}`);

        const last = document.positionAt(document.getText().indexOf("Text(l10n(\"\")).pad")).line;
        const complete = async character => {
            const position = new vscode.Position(last, character);
            const list = await vscode.commands.executeCommand("vscode.executeCompletionItemProvider", page, position);
            return list.items.map(item => item.label.label ?? item.label);
        };
        const keys = await complete(11);
        assert.ok(keys.includes("InAppSounds"), keys.join());
        const modifiers = await complete(document.lineAt(last).text.length);
        assert.ok(modifiers.includes("padding"), modifiers.join());
        lines.push(`completion: ${keys.length} keys, ${modifiers.length} modifiers`);

        await vscode.commands.executeCommand("undo");
        await vscode.commands.executeCommand("undo");
        await until("no mistakes", () => vscode.languages.getDiagnostics(page).length === 0);
        lines.push("ALL RIGHT");
    } catch (error) {
        lines.push(`WRONG: ${error.stack}`);
    }
    fs.writeFileSync(report, lines.join("\n") + "\n");
}

module.exports = { run };
