#!/usr/bin/env python3
"""Headless integration probe for LAB440_EDITOR. Writes one patch edit per host.

The editor process receives an inherited datagram socket on stdin. Exercise
the v2 editor bridge through the real host without requiring GPU resources.
"""
from socket import socket
from struct import pack_into, unpack_from
import sys

with socket(fileno=0) as ui:
    ui.settimeout(8)
    first = ui.recv(8192)
    visible, width, height = unpack_from("<BII", first)
    assert visible and width and height and int(sys.argv[1])
    before = first[9:]
    assert before[:6] == b"L440\x02\x00"
    after = bytearray(before)
    pack_into("<H", after, 6, 12)  # factory program plus custom overrides
    # Header, three instrument settings, then IDs 159..199 and 256..351.
    for slot, value in ((4, 0.3125), (41 + 273 - 256, 0.25), (41 + 339 - 256, 0.375)):
        pack_into("<f", after, 20 + 4 * slot, value)
    ui.send(before + after)
    while True:
        packet = ui.recv(8192)
        if packet[9:] == after:
            print("Lab 440 editor acknowledged", sys.argv[1], flush=True)
        if not packet[0]:
            break
