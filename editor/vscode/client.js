const { spawn } = require("child_process");

class Client {
    constructor(command, onNotice, onEnd) {
        this.waiting = new Map();
        this.last = 0;
        this.received = Buffer.alloc(0);
        this.onNotice = onNotice;
        this.process = spawn(command, [], { stdio: ["pipe", "pipe", "ignore"], windowsHide: true });
        this.process.stdout.on("data", data => this.read(data));
        this.process.stdin.on("error", () => { });
        const end = error => {
            if (!this.ended) {
                this.ended = true;
                this.waiting.forEach(answer => answer(null));
                this.waiting.clear();
                onEnd(error);
            }
        };
        this.process.on("error", end);
        this.process.on("exit", () => end());
    }

    read(data) {
        this.received = Buffer.concat([this.received, data]);
        for (; ;) {
            const head = this.received.indexOf("\r\n\r\n");
            if (head < 0) {
                return;
            }
            const length = Number(/content-length: *(\d+)/i.exec(this.received.toString("ascii", 0, head))[1]);
            const end = head + 4 + length;
            if (this.received.length < end) {
                return;
            }
            const message = JSON.parse(this.received.toString("utf8", head + 4, end));
            this.received = this.received.subarray(end);
            if (message.method) {
                this.onNotice(message.method, message.params);
            } else {
                const answer = this.waiting.get(message.id);
                this.waiting.delete(message.id);
                answer?.(message.result ?? null);
            }
        }
    }

    write(message) {
        const body = Buffer.from(JSON.stringify({ jsonrpc: "2.0", ...message }), "utf8");
        this.process.stdin.write(`Content-Length: ${body.length}\r\n\r\n`);
        this.process.stdin.write(body);
    }

    tell(method, params) {
        if (!this.ended) {
            this.write({ method, params });
        }
    }

    ask(method, params) {
        if (this.ended) {
            return Promise.resolve(null);
        }
        const id = ++this.last;
        return new Promise(answer => {
            this.waiting.set(id, answer);
            this.write({ id, method, params });
        });
    }

    async stop() {
        await this.ask("shutdown", null);
        this.tell("exit", null);
    }
}

module.exports = { Client };
