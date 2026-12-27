const fs = require("fs");
const Module = require("module");
const path = require("path");

const root = path.join(__dirname, "..", "..");

function resources() {
    const base = process.env.VSCODE || path.join(process.env.LOCALAPPDATA || "", "Programs", "Microsoft VS Code");
    const places = [base, ...(fs.existsSync(base) ? fs.readdirSync(base).map(x => path.join(base, x)) : [])];
    const found = places.map(x => path.join(x, "resources", "app")).find(x => fs.existsSync(path.join(x, "node_modules.asar")));
    if (!found) {
        throw new Error("VS Code wasn't found: set VSCODE to its folder");
    }
    return found;
}

const app = resources();
const archive = fs.readFileSync(path.join(app, "node_modules.asar"));
const files = JSON.parse(archive.toString("utf8", 16, 16 + archive.readUInt32LE(12)));

function read(name) {
    const entry = name.split("/").reduce((at, part) => at.files[part], files);
    const from = 8 + archive.readUInt32LE(4) + Number(entry.offset);
    return archive.toString("utf8", from, from + entry.size);
}

function load(name) {
    const main = path.posix.join(name, JSON.parse(read(`${name}/package.json`)).main);
    const loaded = new Module(main);
    loaded._compile(read(main), main);
    return loaded.exports;
}

async function open() {
    const { Registry, parseRawGrammar, INITIAL } = load("vscode-textmate");
    const oniguruma = load("vscode-oniguruma");
    await oniguruma.loadWASM(fs.readFileSync(path.join(app, "node_modules.asar.unpacked", "vscode-oniguruma", "release", "onig.wasm")));
    const file = path.join(root, "editor", "vscode", "syntaxes", "loom.tmLanguage.json");
    const registry = new Registry({
        onigLib: Promise.resolve({
            createOnigScanner: patterns => new oniguruma.OnigScanner(patterns),
            createOnigString: text => new oniguruma.OnigString(text)
        }),
        loadGrammar: async () => parseRawGrammar(fs.readFileSync(file, "utf8"), file)
    });
    return { grammar: await registry.loadGrammar("source.loom"), start: INITIAL };
}

function tokens(opened, source) {
    let state = opened.start;
    const lines = source.split(/\r?\n/).map(text => {
        const result = opened.grammar.tokenizeLine(text, state);
        state = result.ruleStack;
        return result.tokens.map(x => ({ text: text.slice(x.startIndex, x.endIndex), scopes: x.scopes.slice(1).map(s => s.replace(/\.loom$/, "")) }));
    });
    return { lines, isClosed: state.depth === (source.startsWith(converted.trim()) ? 2 : 1) };
}

function pages(folder, found = []) {
    for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
        const at = path.join(folder, entry.name);
        if (entry.isDirectory() && entry.name !== "target" && entry.name !== "node_modules" && !entry.name.startsWith(".")) {
            pages(at, found);
        } else if (entry.name.endsWith(".loom")) {
            found.push(at);
        }
    }
    return found;
}

const converted = "// converted\n";

function check(opened, name, prefix) {
    let wrong = 0;
    let source = "";
    for (const line of fs.readFileSync(path.join(__dirname, name), "utf8").split(/\r?\n/)) {
        const expected = /^\s+(\S+) = (.+)$/.exec(line);
        if (!expected) {
            source = line.replace(/⏎/g, "\n");
            continue;
        }
        const all = tokens(opened, prefix + source).lines.slice(prefix ? 1 : 0).flat();
        const at = all.filter(x => x.text.trim() === expected[1]);
        const got = at.length ? at[at.length - 1].scopes.at(-1) || "none" : "not a token of its own";
        if (got !== expected[2]) {
            wrong++;
            console.log(`${source}\n    ${expected[1]} is ${got}, not ${expected[2]}`);
        }
    }
    return wrong;
}

function page(at) {
    const source = fs.readFileSync(at, "utf8");
    const isNew = path.dirname(at) === path.join(root, "tests", "language");
    return isNew ? converted + source : source;
}

async function main() {
    const opened = await open();
    if (process.argv[2]) {
        for (const line of tokens(opened, page(path.resolve(process.argv[2]))).lines) {
            console.log(line.filter(x => x.text.trim()).map(x => `${x.text}<${x.scopes.join(" ")}>`).join(" "));
        }
        return;
    }

    let wrong = check(opened, "grammar.txt", "") + check(opened, "converted.txt", converted);
    let count = 0;
    for (const at of pages(root)) {
        count++;
        const { lines, isClosed } = tokens(opened, page(at));
        const illegal = lines.flat().find(x => x.scopes.some(scope => scope.startsWith("invalid")));
        if (!isClosed || illegal) {
            wrong++;
            console.log(`${path.relative(root, at)}: ${illegal ? `${illegal.text} is marked as wrong` : "something stays open at its end"}`);
        }
    }
    console.log(wrong ? `${wrong} wrong` : `all right, with ${count} pages`);
    process.exitCode = wrong ? 1 : 0;
}

main();
