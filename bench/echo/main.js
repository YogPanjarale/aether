// The `echo` benchmark's server: accepts one connection on port 7311,
// sends back whatever it's sent until the client closes it, then exits.
const net = require("net");

const server = net.createServer((conn) => {
  server.close(); // one connection only
  conn.on("data", (data) => conn.write(data));
  conn.on("end", () => conn.end());
});
server.listen(7311);
