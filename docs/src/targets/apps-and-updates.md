# Apps, updates and live development

Embedded development is usually slow: change a line, rebuild everything, reflash the whole chip, wait for the reboot. Updating a device in the field is slower still, and riskier. [Toit](https://toit.io) showed that microcontroller development doesn't have to be like this. Its Jaguar tool reloads code on an ESP32 over Wi-Fi in a couple of seconds, and its applications are installed and updated as separate containers rather than as one monolithic firmware image.

Aether borrows those two ideas, the fast loop and independently updatable apps, and adapts them to a language that compiles ahead of time and must keep its real-time guarantees:

| | Toit | Aether |
| --- | --- | --- |
| Execution | Bytecode on a virtual machine | Native code compiled ahead of time; no VM, no garbage collector |
| Memory | Managed heap | Fixed budgets, checked at compile time |
| Live development | Jaguar: reload over Wi-Fi | `aether dev`: instant in the simulator and browser; delta flashing on hardware |
| Separately installed code | Containers | **App slots** with budgets, CPU reservations and declared interfaces |
| Timing | Not a goal | Each slot has a CPU reservation the schedule analysis includes |

## Live development

`aether dev` watches your source, rebuilds on every save and pushes the result to wherever the program runs:

```sh
$ aether dev --sim                     # simulator: restart in place, keep the simulated clock
$ aether dev --browser                 # browser: reload the module, keep page state where possible
$ aether dev --device /dev/ttyACM0     # hardware: delta update over USB or serial
$ aether dev --device rover-3.local    # hardware: delta update over the network
```

On hardware, Aether cannot swap bytecode into a running VM the way Toit does, because there is no VM. It does the next best thing:

- **Incremental builds.** Only changed modules are recompiled; `aether check` stays fast enough to run on every keystroke.
- **Delta updates.** Only the changed flash pages are sent, which for a one-line change is usually a small fraction of the image.
- **A/B partitions.** The new image is written to the inactive partition and the device switches over at a safe point, so a broken build never leaves the board unbootable.

The loop is longer than a VM reload, and how long depends on the link and the flash. The simulator and the browser are where you iterate fastest, which is why every embedded program also runs in `aether sim`.

## App slots

Many devices are really a stable base plus a part that changes often: a rover's motor control and safety logic, plus a payload application; a sensor gateway's drivers and network stack, plus a customer's data processing. Reflashing everything to change the second part means re-verifying the first. **App slots** let the base declare a place where separately built apps can be installed, updated and removed.

The base system declares the slot and everything an app in it may use:

```aether src/main.ae
@profile(realtime)
system RoverBase {
    topic pose: Topic<Pose>
    channel payload_cmds: Channel<PayloadCommand, capacity = 8, overflow = reject>

    slot payload: AppSlot<
        flash = 256 KiB, ram = 48 KiB,
        cpu = 15% every 100 ms,              // CPU reservation, enforced by the scheduler
        uses = (net, await, alloc),          // the most an app may do
    > provides {
        subscribe pose                       // apps may read poses
        receive payload_cmds                 // and receive payload commands
        service PayloadApi                   // and call the base's payload service
    }
    ...
}
```

An app is an ordinary Aether system built against that slot:

```aether payload_app/src/main.ae
@app(slot = "payload", base = "rover-base ^2.0")
system CameraApp {
    async task capture {
        loop {
            let cmd = payload_cmds.recv().await
            ...
        }
    }
}
```

```sh
$ aether app build                             # checks the app against the slot's contract
$ aether app deploy --device rover-3 --slot payload
```

### What keeps the base safe

The base and its apps are analysed separately, and each analysis is complete on its own:

- **The base assumes the worst.** Its schedule analysis treats the slot as a task that uses its full CPU reservation, 15 ms in every 100 ms, so the base's deadlines hold whatever app is installed, or none.
- **The app is checked against the contract.** Its memory must fit `flash` and `ram`, its effects must be within `uses`, and it may touch only what the slot `provides`. An app that tries to import `hw` or a peripheral the base owns is rejected when it is built, not when it runs.
- **The scheduler enforces the reservation.** An app that runs longer than its budget is suspended until the next period, so a bug in the app cannot starve the base.
- **The hardware enforces the memory.** On chips with a memory protection unit, each slot runs in its own protected region. On chips without one, apps cannot be isolated in hardware, so the toolchain accepts only apps that are signed and were statically checked against the slot; untrusted apps need an MPU.
- **Faults stay in the slot.** A fault in an app is handled by the base's `supervise` block like any other task's fault: restart the app, unload it, or switch the base to a safe mode.

### Installing and updating

Apps are signed. The base verifies the signature and the slot contract version, writes the app to the slot's inactive half, and switches over between task releases. If the new app faults repeatedly within its first minutes, the base rolls back to the previous version.

Because the base and its apps are updated separately, they will run in different version combinations. The interface between them uses [schemas](../contracts/schemas.md) and [services](../contracts/services.md), so the compatibility rules that protect a spacecraft from its ground software also protect a base from its apps.

## Code splitting in the browser

The browser has the same problem in a different form: a dashboard should not download its log viewer, map and firmware-update screen before showing the first number. A module marked `@load(lazy)` is compiled to a separate WebAssembly chunk and fetched the first time it is used:

```aether
@load(lazy)
import views.firmware_update      // its own .wasm file, downloaded on first use

async fn open_update_screen() uses net, await, io {
    let view = firmware_update.load().await?     // fetches and instantiates the chunk
    view.show()
}
```

The `download` budget then applies to the first chunk, which is what decides how quickly the page appears, and `aether report size` lists each chunk separately.

:::planned Status
`aether dev` with the simulator and the browser is part of 0.2. Delta updates to hardware, app slots, MPU isolation and signed deployment are designed for 0.3, after schemas and services, which the slot interfaces depend on. Fleet-wide deployment, rolling an app out to many devices at once, is planned after that.
:::

:::design Why not a VM?
A bytecode VM is what makes Toit's live reloading and containers simple, and it is a good trade for the devices Toit targets. Aether's targets include hard real-time control and small WebAssembly downloads, where an interpreter's speed, a garbage collector's pauses and the VM's own size are costs that cannot be budgeted away. So Aether keeps native code and recovers as much of the workflow as it can with incremental builds, delta updates and slots whose contracts the compiler checks.
:::
