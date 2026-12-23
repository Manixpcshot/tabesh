"""A stand-in for OpenRGB's SDK server with two made-up devices, for the smoke
test and for trying the Control page without the hardware. Speaks protocol 4.

    python fake-openrgb.py LOG             serve on 127.0.0.1:6742, log commands
    python fake-openrgb.py --dump FILE     write the motherboard's data block
"""

import socket
import struct
import sys

SPEED, BRIGHTNESS, PER_LED, MODE_COLOR = 1, 1 << 4, 1 << 5, 1 << 6


def text(value):
    data = value.encode() + b"\0"
    return struct.pack("<H", len(data)) + data


def colors(count):
    return struct.pack("<H", count) + bytes([255, 0, 0, 0]) * count


def mode(name, flags, color_mode, speed=0, brightness=0):
    # value, flags, speed min/max, brightness min/max, colours min/max,
    # speed, brightness, direction, colour mode; then the mode's own colours.
    limits = (0, 10 if flags & SPEED else 0, 0, 50 if flags & BRIGHTNESS else 0)
    own = 1 if flags & MODE_COLOR else 0
    fields = (0, flags, *limits, own, own, speed, brightness, 0, color_mode)
    return text(name) + struct.pack("<12I", *fields) + colors(own)


def zone(name, leds_min, leds_max, leds):
    # name, linear type, sizes, no matrix map, no segments
    return text(name) + struct.pack("<iIIIHH", 1, leds_min, leds_max, leds, 0, 0)


def device(kind, name, modes, zones, leds):
    body = struct.pack("<i", kind) + text(name)
    for value in ("Test vendor", "Test device", "1.0", "", "test"):
        body += text(value)
    body += struct.pack("<Hi", len(modes), 0) + b"".join(modes)
    body += struct.pack("<H", len(zones)) + b"".join(zones)
    body += struct.pack("<H", leds)
    body += b"".join(text(f"LED {n}") + struct.pack("<I", n) for n in range(leds))
    body += colors(leds)
    return struct.pack("<I", len(body) + 4) + body


DEVICES = [
    device(
        0,
        "Test Motherboard",
        [
            mode("Direct", PER_LED, 1),
            mode("Rainbow", SPEED | BRIGHTNESS, 0, speed=5, brightness=50),
            mode("Off", 0, 0),
            mode("Static", MODE_COLOR, 2),
        ],
        [zone("Chipset", 1, 1, 1), zone("ARGB Header 1", 0, 120, 18)],
        19,
    ),
    device(1, "Test RAM", [mode("Static", MODE_COLOR, 2)], [zone("DRAM", 8, 8, 8)], 8),
]


def read(connection, count):
    data = b""
    while len(data) < count:
        part = connection.recv(count - len(data))
        if not part:
            raise ConnectionError
        data += part
    return data


def serve(log):
    server = socket.create_server(("127.0.0.1", 6742))
    print("ready", flush=True)
    while True:
        connection, _ = server.accept()
        try:
            while True:
                _, index, packet, size = struct.unpack("<4sIII", read(connection, 16))
                data = read(connection, size)
                answer = None
                if packet == 40:
                    answer = struct.pack("<I", 4)
                elif packet == 0:
                    answer = struct.pack("<I", len(DEVICES))
                elif packet == 1:
                    answer = DEVICES[index]
                elif packet == 150:  # No saved profiles.
                    answer = struct.pack("<IH", 6, 0)
                elif packet != 50:
                    with open(log, "a") as file:
                        file.write(f"{packet} {index} {data.hex()}\n")
                if answer is not None:
                    header = struct.pack("<4sIII", b"ORGB", index, packet, len(answer))
                    connection.sendall(header + answer)
        except (ConnectionError, OSError):
            connection.close()


if __name__ == "__main__":
    if sys.argv[1] == "--dump":
        with open(sys.argv[2], "wb") as file:
            file.write(DEVICES[0])
    else:
        serve(sys.argv[1])
