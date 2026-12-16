// The `conns` benchmark's server: accepts 100 connections on port 7313,
// sending back whatever each is sent until the client closes it; exits
// when all 100 have closed.
const net = require("net");

let accepted = 0;
let open = 0;
const server = net.createServer((c) => {
  accepted++;
  open++;
  if (accepted === 100) server.close();
  c.on("data", (d) => c.write(d));
  c.on("error", () => {});
  c.on("close", () => {
    open--;
  });
});
server.listen(7313);
