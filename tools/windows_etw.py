"""Bounded real-time ETW reader for the two isolated x64 KeyLab monitors."""
import ctypes as c
import struct
import threading
import time


def enable_filtered(api, handle, guid, keywords, ids):
    """Windows x64 ENABLE_TRACE_PARAMETERS v2 with an event ID allowlist."""
    params = None
    if ids:
        ids = sorted(ids)
        event_filter = c.create_string_buffer(struct.pack("<BBH" + "H"*len(ids), 1, 0, len(ids), *ids))
        descriptor = c.create_string_buffer(struct.pack("<QII", c.addressof(event_filter),
                                                         4 + 2*len(ids), 0x80000200))
        params = c.create_string_buffer(48)
        c.c_uint32.from_buffer(params, 0).value = 2
        c.c_void_p.from_buffer(params, 32).value = c.addressof(descriptor)
        c.c_uint32.from_buffer(params, 40).value = 1
    return api.EnableTraceEx2(handle, c.byref(guid), 1, 5, c.c_uint64(keywords),
                              c.c_uint64(0), 0, params)


def capture(*, monitor, write, stop, limit, session, provider, keywords, events, ids, origin_us=None):
    api = c.WinDLL("advapi32", use_last_error=True)
    handle = c.c_uint64()
    props = (c.c_uint32 * 512)()
    # EVENT_TRACE_PROPERTIES with space for the session name.
    props[0], props[10], props[11] = c.sizeof(props), 2, 0x20000
    props[12], props[13], props[14] = 64, 8, 64
    props[16], props[17], props[29] = 0x100, 1, 120  # real-time only
    name = "KeyLab-" + session
    logfile = c.create_string_buffer(448)  # EVENT_TRACE_LOGFILEW, x64
    logger = c.create_unicode_buffer(name)
    c.c_void_p.from_buffer(logfile, 8).value = c.addressof(logger)
    c.c_uint32.from_buffer(logfile, 28).value = 0x10000100
    # ClientContext 2 timestamps are FILETIME. Paired observers share one origin.
    first = [None if origin_us is None else (origin_us + 11_644_473_600_000_000) * 10]
    errors = []

    @c.WINFUNCTYPE(None, c.c_void_p)
    def receive(record):
        try:
            if c.string_at(record + 24, 16) != provider:
                return
            event = c.c_uint16.from_address(record + 40).value
            if event not in events:
                return
            version = c.c_uint8.from_address(record + 42).value
            length = c.c_uint16.from_address(record + 86).value
            ptr = c.c_void_p.from_address(record + 96).value
            if not ptr or not length:
                return
            ticks = c.c_int64.from_address(record + 16).value
            if first[0] is None:
                first[0] = ticks
            monitor.receive(event, version, ptr, length, (ticks - first[0]) // 10)
        except Exception as ex:
            if not errors:
                errors.append(type(ex).__name__)

    c.c_void_p.from_buffer(logfile, 424).value = c.cast(receive, c.c_void_p).value
    api.OpenTraceW.restype = c.c_uint64
    trace = None
    worker = None
    result = api.StartTraceW(c.byref(handle), name, c.byref(props))
    if result:
        write(dict(event="error", operation="StartTrace", code=result))
        return 1
    try:
        trace = c.c_uint64(api.OpenTraceW(c.byref(logfile)))
        if trace.value == 0xffffffffffffffff:
            write(dict(event="error", operation="OpenTrace", code=c.get_last_error()))
            return 1
        def consume():
            result = api.ProcessTrace(c.byref(trace), 1, None, None)
            if result:
                errors.append("ProcessTrace-" + str(result))
        worker = threading.Thread(target=consume, daemon=True)
        worker.start()
        guid = c.create_string_buffer(provider)
        result = enable_filtered(api, handle, guid, keywords, ids)
        if result:
            write(dict(event="error", operation="EnableTraceEx2", code=result))
            return 1
        write(dict(event="ready"))
        deadline = time.monotonic() + limit
        next_status = 0
        while time.monotonic() < deadline and not stop.exists() and worker.is_alive() and not errors:
            now = time.monotonic()
            if now >= next_status:
                write(monitor.health())
                next_status = now + 5
            time.sleep(.25)
    finally:
        result = api.ControlTraceW(handle, None, c.byref(props), 1)
        if worker:
            worker.join(4)
        if trace and trace.value != 0xffffffffffffffff:
            api.CloseTrace(trace)
        write(dict(event="stopped", code=result, events_lost=props[22],
                   realtime_buffers_lost=props[25], errors=errors, short=monitor.bad))
    return int(bool(errors or result or monitor.bad or props[22] or props[25]))
