// Stand-in for a Foundry v13 server: same login steps, real socket.io.
import { createServer } from "node:http";
import { randomUUID } from "node:crypto";
import { Server } from "socket.io";
const sessions = new Map();
const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");
const session = (req) => /session=([^;]+)/.exec(req.headers.cookie || "")?.[1];
const http = createServer((req, res) => {
  if (req.url === "/join" && req.method === "GET") {
    const id = randomUUID();
    sessions.set(id, null);
    return res.writeHead(200, { "set-cookie": `session=${id}; Path=/; HttpOnly` }).end("<html></html>");
  }
  if (req.url === "/join" && req.method === "POST") {
    let body = "";
    req.on("data", (d) => (body += d)).on("end", () => {
      const b = JSON.parse(body);
      const ok = b.action === "join" && b.userid === "u1" && b.password === "swordfish" && sessions.has(session(req));
      if (ok) sessions.set(session(req), "u1");
      res.writeHead(ok ? 200 : 401, { "content-type": "application/json" }).end("{}");
    });
    return;
  }
  if (req.url === "/art/voss.png") return res.writeHead(200, { "content-type": "image/png" }).end(png);
  res.writeHead(404).end();
});
const io = new Server(http, { maxHttpBufferSize: 1e8 });
io.on("connection", (socket) => {
  const id = session(socket.request), user = sessions.get(id) ?? null;
  socket.emit("session", { sessionId: id, userId: user });
  socket.on("getJoinData", (reply) => reply({ users: [{ _id: "u1", name: "Gamemaster" }] }));
  socket.on("world", (reply) => reply(user ? {
    folders: [{ _id: "f1", name: "Town", type: "Actor", folder: null }],
    actors: [{ _id: "a1", name: "Voss", type: "npc", folder: "f1", img: "art/voss.png", prototypeToken: { disposition: 0, texture: { src: "art/voss.png" } }, system: {} }],
    items: [{ _id: "i1", name: "Crown of Ash", type: "equipment", folder: null, img: "art/voss.png", system: {} }],
  } : {}));
});
http.listen(30123, "127.0.0.1", () => console.log("mock Foundry on 30123"));
