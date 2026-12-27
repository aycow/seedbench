"""Single-owner Renode transport. All I/O runs on the emulator worker."""
from pathlib import Path
import os
import hashlib
import secrets
import tempfile
import shutil
import socket
import struct
import sys
import subprocess
import threading
import time

from scripts.check_elf import handoff
from hardware.startup import Attempt, StartupError, StartupWatch, peak_resident_mib


# Larger master dispatch intervals can change ADC cadence. Only these
# fixed, ADC-free Seed3 executables passed exact waveform and health checks.
# Preserve the pinned reference clock for arbitrary user-supplied firmware.
_LIVE_GRANTS = frozenset({
    "2b5e8fd87031a03ffcc0c3d0cf773a2faa87e18a6e0b25d75ce76dae961e2a51",  # Stereo
    "c2f8ac702f140130030b7fcff16bfc506a0a160aee50f321daf1bb59e52bb455",  # workload panel
    "7cb659f92b12b998329c3039028a5dab2e190a2e5b3980179edf3aefa68729f2",  # 4
    "8d261c9b39771743372729f87e381b7ad95e18aec6a6eda39855c6d157641ccd",  # 48
    "da26fbf0412f4b9f6cdbe6a494a5e116fc5c39a90e3acb864ad54048cf9e5dfe",  # 128
})


def private_config(directory):
    """Give each monitor a private config and AntShell history, including on Windows.

    Environment.SpecialFolder.ApplicationData ignores a child's APPDATA override.
    The config is created only in a newly allocated private temporary directory.
    """
    directory = Path(directory).absolute()
    path = directory / "renode.config"
    with path.open("x", encoding="utf-8") as config:
        config.write(f"[general]\nhistory-path = {directory / 'history'}\n")
    return ["--config", str(path)]


def monitor_temp(workspace):
    """Keep the extracted native library in a private, Windows-loadable directory."""
    parent = Path(workspace)
    if os.name == "nt" and not str(parent.resolve()).isascii():
        # Renode can expand a short alias back to a Unicode path before loading
        # its DLL. Move just this child's scratch files, never the project.
        fallback = Path(tempfile.gettempdir()).resolve()
        if str(fallback).isascii():
            parent = fallback
    return tempfile.TemporaryDirectory(dir=parent, ignore_cleanup_errors=True)


def temporary_env(directory):
    # Renode scans PIDs in its temp root. A recycled, privileged Windows PID
    # can make that scan abort startup before even reading the platform.
    if os.name!="nt":
        return None
    # Renode 1.17.1 loads its private tlib copy using ANSI LoadLibrary.
    # Let Windows resolve the same directory through its short alias.
    if not str(directory).isascii():
        import ctypes
        alias=ctypes.create_unicode_buffer(32768)
        n=ctypes.windll.kernel32.GetShortPathNameW(str(directory),alias,len(alias))
        if 0<n<len(alias):
            directory=alias.value
        try:
            str(directory).encode("mbcs",errors="strict")
        except UnicodeError:
            raise RuntimeError("Renode needs a Windows-compatible temp path. Enable a local ASCII session location.")
    return dict(os.environ, TMP=directory, TEMP=directory)


class Session:
    def __init__(self, root, renode, elf, *, profile=False, workspace=None, board="seed2-dfm", serial_probe=False, stream_jit=False, live_gc=False):
        if type(stream_jit) is not bool or (stream_jit and (profile or serial_probe)):
            raise ValueError("Early JIT applies only to unobserved streams")
        if type(live_gc) is not bool or (live_gc and not stream_jit):
            raise ValueError("Collector placement requires an unobserved stream")
        self.free_collector = live_gc and os.environ.get("SEEDBENCH_M33_FREE_GC") == "1"
        self.stream_jit = stream_jit
        self.persistent_clock = False
        self.serial_probe = serial_probe
        self.reset = {"seed3": "seed3", "seed2-dfm": "reset"}[board]
        self.root = Path(root)
        self.renode = renode
        self.elf = Path(elf)
        self.profile = profile
        self.out = Path(workspace) if workspace else self.root / "out"
        self.now = 0
        self.sock = self.proc = None
        self.skipped_log_bytes = 0
        self.launched_at = self.first_output_s = None

    def _drain(self):
        # Keep a diagnostic prefix plus the tail containing the completion
        # marker. Always drain the pipe, even after reaching the size cap.
        head = 262144
        suffix = b''
        tail = bytearray()
        with self.proc.stdout as source, self.log.open("wb", buffering=0) as target:
            while data := source.read1(8192):
                if self.first_output_s is None and self.launched_at is not None:
                    self.first_output_s = time.monotonic()-self.launched_at
                if hasattr(self,"attempt"):
                    self.attempt.observe(suffix + data)
                suffix = data[-48:]
                take = min(head, len(data))
                if take:
                    target.write(data[:take])
                    head -= take
                tail.extend(data[take:])
                if len(tail) > 65536:
                    self.skipped_log_bytes += len(tail)-65536
                    del tail[:-65536]
            if self.skipped_log_bytes:
                target.write(f"\n[...] skipped {self.skipped_log_bytes} diagnostic bytes\n".encode())
            target.write(tail)

    def __enter__(self):
        self.attempt = Attempt("session")
        try:
            return self._connect()
        except BaseException as exc:
            code = self.proc.poll() if self.proc is not None else None
            reason = str(exc) if isinstance(exc, StartupError) else "startup failed"
            cleanup = "complete"
            try:
                if self.proc is not None:
                    self.close(abort=True)
                elif hasattr(self, "temp"):
                    self.temp.cleanup()
            except OSError:
                cleanup = "check temporary files"
            if not isinstance(exc, Exception):
                raise
            raise self.attempt.failure(exc, reason, exitCode=code, cleanup=cleanup,
                firstOutputMs=None if self.first_output_s is None else round(1000*self.first_output_s,2),
                child="not created" if self.launched_at is None else ("exited" if code is not None else "no exit observed")) from exc

    def _connect(self):
        self.attempt.step("workspace")
        self.out.mkdir(exist_ok=True)
        with tempfile.TemporaryFile(dir=self.out):
            pass
        self.attempt.step("firmware-preparation")
        directory = self.out.relative_to(self.root).as_posix()
        self.log = self.out / "session.log"
        image = self.out / "session.elf"
        if self.elf.resolve() != image.resolve():
            shutil.copyfile(self.elf, image)
        if self.elf.read_bytes() != image.read_bytes():
            raise ValueError("Session ELF copy differs")
        if self.stream_jit:
            self.stream_image = hashlib.sha256(image.read_bytes()).hexdigest()
        token = secrets.token_hex(16)
        commands = ['echo "DR_MODELS_BEGIN"', "emulation SetAdvanceImmediately true", "$elf=@out/session.elf",
                    f"include @platforms/{self.reset}.resc", *handoff(image.read_bytes()),
                    "include @peripherals/H750Adc.cs",
                    "machine LoadPlatformDescription @platforms/controls.repl",
                    "include @hardware/Bridge.cs", "logLevel 2"]
        if self.serial_probe:
            commands.append('machine LoadPlatformDescriptionFromString "probe: WireProbe @ spi1"')
        if self.profile:
            from profiling import cpu, memory
            functions = cpu.functions(memory.analyze(self.elf))
            callback = cpu.callback_address(functions, None)
            (self.out / "session.functions.trace").write_text("".join(f"{n}\n" for n in functions))
            (self.out / "session.trace").write_bytes(b"")
            commands += ["include @profiling/Observer.cs",
                         f"cpu BeginStreamObservation @out/session.functions.trace {callback}",
                         "cpu WatchAudio sai dma1 dmamux"]
        self.attempt.step("local-communication")
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)
            listener.settimeout(0.2)
            port = listener.getsockname()[1]
            commands.append('echo "DR_BRIDGE_READY"')
            commands.append(f'cpu ServeSeed sai sai.codec dma1 {port} "{token}"')
            if self.profile:
                commands.append("cpu SaveObservation @out/session.trace")
            commands += ['echo "SESSION_FINISHED"', "quit"]
            commands = [c.replace("@out/", "@"+directory+"/") for c in commands]
            (self.out / "session.resc").write_text("\n".join(commands)+"\n")
            self.log.write_bytes(b"")
            # ConsoleIOSource enqueues EOF forever on a closed stream.
            self.attempt.step("workspace")
            self.launched_at = time.monotonic()
            self.temp = monitor_temp(self.out)
            self.attempt.step("process-creation", connection="listening")
            child_env = temporary_env(self.temp.name)
            if self.stream_jit:
                # Avoid a cold tier switch during presentation. Scoped to this child.
                child_env = dict(os.environ if child_env is None else child_env, DOTNET_TieredCompilation="0")
                # Only the live Renode child receives the fixed value. The
                # packaged launcher still rejects inherited runtime settings.
                if self.free_collector:
                    child_env["DOTNET_GCNoAffinitize"] = "1"
            self.proc = subprocess.Popen([self.renode, *private_config(self.temp.name), "--disable-xwt", "--plain", "--console",
                                          "-e", f"include @{directory}/session.resc"], cwd=self.root, env=child_env,
                                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            self.popen_s = time.monotonic()-self.launched_at
            self.attempt.step("renode-initialization", child="running", pid=self.proc.pid)
            self.reader = threading.Thread(target=self._drain, name="Renode diagnostics", daemon=True)
            self.reader.start()
            self._await_bridge(listener, token)
            return self

    def _await_bridge(self, listener, token, timeout=60):
        watch = StartupWatch(time.monotonic(), timeout)
        sample_at = 0
        while True:
            cancel = getattr(sys, "daisy_cancel", None)
            if cancel is not None and cancel.is_file():
                cancel.unlink(missing_ok=True)
                raise StartupError("cancelled by user")
            if self.proc.poll() is not None:
                raise StartupError("Renode exited before connecting")
            now = time.monotonic()
            peak = None
            if now >= sample_at:
                peak = peak_resident_mib(self.proc)
                sample_at = now+1
            prior_credit = watch.recovered_gap
            remaining = watch.observe(now, self.attempt.stage, peak, self.first_output_s is not None)
            if watch.recovered_gap and not prior_credit:
                self.attempt.record.update(
                    pollingRecoveryCount=1, discountedPollGapMs=round(1000*watch.recovered_gap, 2),
                    recoveryStage=self.attempt.stage)
                if hasattr(sys, "daisy_mark"):
                    sys.daisy_mark("startup-polling-recovery")
                self.attempt.save("resumed after polling gap")
            self.attempt.record.update(peakStartupMiB=watch.peak,
                longestPollGapMs=round(1000*watch.longest_gap, 2),
                lastProgressMs=round(1000*(watch.last-self.launched_at), 2),
                inactivityLimitSeconds=timeout, activeLimitSeconds=2.5*timeout,
                absoluteLimitSeconds=round(2.5*timeout+watch.recovered_gap, 3))
            if remaining <= 0:
                if timeout > 0 and watch.longest_gap >= timeout and not watch.recovered_gap:
                    raise StartupError("startup polling stalled for an entire timeout interval")
                raise StartupError("connection deadline expired")
            listener.settimeout(min(remaining, 0.2))
            try:
                self.sock, _ = listener.accept()
            except TimeoutError:
                continue
            self.attempt.step("handshake", connection="connected")
            self.sock.settimeout(2)
            if self._receive(len(token)) != token.encode():
                raise StartupError("wrong session handshake")
            self.sock.settimeout(45)
            self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            self.ready_s = time.monotonic()-self.launched_at
            self.attempt.step("firmware-startup", connection="verified", readyMs=round(self.ready_s*1000,2))
            return

    def _receive(self, n):
        data = self.sock.recv(n)
        if len(data) == n:
            return data
        parts = bytearray(data)
        while len(parts) < n:
            if not data:
                raise ConnectionError(f"Renode closed the session, inspect {self.log}")
            data = self.sock.recv(n - len(parts))
            parts.extend(data)
        return bytes(parts)

    def _request(self, op, pin=0, value=0, *, data=b"", length=0):
        self.sock.sendall(struct.pack("<iiq", op, pin, value)+data)
        packet = self._receive(length+8)
        self.now, = struct.unpack_from("<Q", packet, length)
        return packet[:length]

    def advance(self, ns):
        if type(ns) is not int or not 0 < ns <= 10**10:
            raise ValueError("Expected a positive interval of at most ten seconds")
        target = self.now + ns
        self._request(1, value=ns)
        if self.now != target:
            raise RuntimeError(f"Virtual time {self.now} differs from requested {target}")

    def digital(self, pin, high):
        self._request(2, pin, int(high))

    def analog(self, source, fraction):
        if not 0 <= fraction <= 1:
            raise ValueError("Analog input outside 0..1")
        self._request(3, source, round(fraction*1_000_000))

    def gpio(self, pin):
        mode, inputs, outputs = struct.unpack("<III", self._request(4, pin, length=12))
        bit = pin % 16
        return dict(mode=("input", "output", "alternate", "analog")[(mode >> (bit*2)) & 3],
                    idr=bool(inputs & (1 << bit)), odr=bool(outputs & (1 << bit)))

    def stats(self):
        fields = ["instructions", "slots", "slot_hz", "underruns", "overruns"]
        fields += [f"{s}_{k}" for s in ("tx", "rx", "adc") for k in ("words", "errors", "length")]
        values = struct.unpack("<QQ12I", self._request(5, length=64))
        return dict(zip(fields, values), virtual_ns=self.now)

    def memory(self):
        fields = ("managed_bytes heap_bytes committed_bytes fragmented_bytes allocated_bytes "
                  "gc_pause_ns gen0 gen1 gen2 codec_bytes server_gc tlib_bytes tlib_allocations "
                  "tlib_largest_bytes code_buffer_candidate").split()
        data = self._request(9, length=8*len(fields))
        return dict(zip(fields, struct.unpack("<15q", data)), virtual_ns=self.now)

    def health(self):
        state = self.stats()
        pc, vector, halted = struct.unpack("<III", self._request(10, length=12))
        return dict(state, pc=pc, exception=vector, halted=bool(halted),
                    log_bytes_skipped=self.skipped_log_bytes)

    def receive_uart(self, value):
        """Send one external byte to the USART1 model between virtual slices."""
        if not self.serial_probe or not 0 <= value < 256:
            raise ValueError("Enable the serial probe and supply one byte")
        self._request(13, value=value)

    def serial_prefix(self):
        if not self.serial_probe:
            raise RuntimeError("Serial probe disabled")
        n, spi, m, uart = struct.unpack("<I4096sI4096s", self._request(12, length=8200))
        return dict(spi1=spi[:n].hex(), usart1=uart[:m].hex())

    def audio_direct(self, enabled):
        """Opt into endpoint dispatch only on unobserved, stock Seed sessions."""
        if type(enabled) is not bool or self.profile or self.serial_probe:
            raise ValueError("Direct DMA requires an uninstrumented Seed session")
        self._request(14, int(enabled), length=8)

    def stream_clock(self, enabled):
        """Hold the dispatchers across bounded grants on a pinned, single-board stream."""
        if type(enabled) is not bool or self.profile or self.serial_probe:
            raise ValueError("Persistent clock requires an uninstrumented Seed session")
        self._request(15, int(enabled))
        self.persistent_clock = enabled

    def fast_stream(self, enabled):
        """Opt in to transfer-sized master grants only on single-owner live streams."""
        if (type(enabled) is not bool or self.profile or self.serial_probe
                or not self.persistent_clock or not self.stream_jit):
            raise ValueError("Fast grants require a persistent, uninstrumented streaming session")
        eligible = self.reset == "seed3" and self.stream_image in _LIVE_GRANTS
        if enabled and eligible:
            state = self.stats()
            eligible = state["slot_hz"] == 96029 and state["slots"] > 0 and state["slots"] % 2 == 0
        self._request(33, int(enabled and eligible))
        return enabled and eligible

    def request_timer(self):
        if self._request(11, length=4) != struct.pack("<I", 1):
            raise RuntimeError("Process timer request unavailable on this OS")

    def profile_report(self):
        if self.proc or not self.profile:
            raise RuntimeError("Close a profiled session before reading its report")
        from profiling import cpu, memory
        from profiling.trace import parse_trace
        elf = self.out/"session.elf"
        layout = memory.analyze(elf)
        functions = cpu.functions(layout)
        rows = parse_trace(self.out/"session.trace")
        names = ("events_kept", "events_dropped", "event_characters",
                 "unattributed_visits", "omitted_edges", "omitted_touches")
        coverage = dict(zip(names, rows["coverage"][0]), log_bytes_skipped=self.skipped_log_bytes)
        memory.runtime(layout, rows, self.log.read_text(errors="replace"), True)
        counts = cpu.analyze(elf, functions, rows, cpu.callback_address(functions, None))
        return dict(memory=layout, cpu=counts, coverage=coverage)

    def watch(self, pin):
        self._request(7, pin)

    def pwm(self, pin):
        period, high, edges = struct.unpack("<QQQ", self._request(8, pin, length=24))
        return dict(period_ns=period or None, duty=high/period if period else None, edges=edges)

    def wait_for_audio(self, board, deadline_ns):
        """Advance real initialization in bounded slices. Never skip code."""
        while True:
            state = self.health()
            if state["halted"] or state["exception"] in (3, 4, 5, 6):
                raise RuntimeError(f"CPU fault or halt at PC 0x{state['pc']:08x}")
            if state["slots"]:
                self.align()
                return True
            if self.now >= deadline_ns:
                return False
            board.advance(min(50_000_000, deadline_ns - self.now))

    def align(self):
        state = self.stats()
        if state["slot_hz"] != 96029 or not state["slots"]:
            raise ValueError(f"Expected active 48 kHz stereo SAI, got {state}")
        if state["slots"] % 2:
            self.advance(10414)
        return self.stats()

    def exchange(self, pcm):
        if len(pcm) % 4 or not 4 <= len(pcm) <= 65536:
            raise ValueError("Supply 1..16384 stereo PCM16 frames")
        return self._request(6, len(pcm)//4, data=pcm, length=len(pcm))

    def exchange_into(self, pcm, dest):
        """Single-owner fixed block fast path. Socket reads can be fragmented."""
        n = len(pcm)
        if len(dest) != n or n % 4 or not 4 <= n <= 65536:
            raise ValueError("Expected matching stereo buffers")
        if getattr(self, "_size", None) != n:
            self._tx = memoryview(bytearray(16+n))
            struct.pack_into("<iiq", self._tx, 0, 6, n//4, 0)
            self._rx = memoryview(bytearray(n+8))
            self._payload = self._rx[:n]
            self._size = n
        self._tx[16:] = pcm
        self.sock.sendall(self._tx)
        view = self._rx
        while True:
            got = self.sock.recv_into(view)
            if got == len(view):
                break
            if not got:
                raise ConnectionError("Renode disconnected mid-block")
            view = view[got:]
        self.now, = struct.unpack_from("<Q", self._rx, n)
        memoryview(dest)[:] = self._payload

    def close(self, abort=False):
        if self.proc is None:
            return
        try:
            if self.sock:
                try:
                    if not abort:
                        self.sock.sendall(bytes(16))
                finally:
                    self.sock.close()
            if abort and self.proc.poll() is None:
                self.proc.terminate()
            status = self.proc.wait(timeout=15)
            self.reader.join(timeout=3)
            if not abort:
                with self.log.open("rb") as log:
                    log.seek(max(0, self.log.stat().st_size-65536))
                    if status or b"SESSION_FINISHED" not in log.read():
                        raise RuntimeError(f"Renode failed, inspect {self.log}")
        finally:
            if self.proc.poll() is None:
                self.proc.kill()
                self.proc.wait()
            self.proc.stdin.close()
            self.reader.join(timeout=3)
            self.proc = self.sock = None
            self.temp.cleanup()

    def __exit__(self, kind, value, tb):
        self.close(abort=kind is not None)
