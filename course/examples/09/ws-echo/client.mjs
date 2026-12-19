// A WebSocket client for the echo server, using Node's built-in WebSocket.
const ws = new WebSocket("ws://127.0.0.1:7008");
ws.binaryType = "arraybuffer";
let n = 0;
ws.onmessage = (e) => {
  const text = typeof e.data === "string" ? e.data : new TextDecoder().decode(e.data);
  console.log(`client got: ${text}`);
  if (++n === 1) ws.send("hi there"); else ws.close();
};
ws.onclose = () => console.log("client: closed");
