#!/usr/bin/env python3
"""
Inspect DEFLATE blocks in a raw DEFLATE stream or zlib-wrapped stream.

Usage:
  python deflate_inspect.py input.bin
  python deflate_inspect.py input.bin --raw
  python deflate_inspect.py input.bin --matches
  python deflate_inspect.py input.bin --show-literals

The parser reports true DEFLATE block boundaries, block types, bit/byte sizes,
uncompressed sizes, and optionally LZ77 length/distance matches.
"""

import argparse
import sys
import zlib
from pathlib import Path

# RFC 1951 length and distance tables.
LENGTH_BASE = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258]
LENGTH_EXTRA = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0]
DIST_BASE = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577]
DIST_EXTRA = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13]
CODE_LENGTH_ORDER = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]


class BitReader:
    def __init__(self, data):
        self.data = data
        self.bitpos = 0

    def read(self, n):
        if self.bitpos + n > len(self.data) * 8:
            raise EOFError(f"Unexpected end of input at bit {self.bitpos}, wanted {n} bits")
        value = 0
        for i in range(n):
            value |= ((self.data[self.bitpos >> 3] >> (self.bitpos & 7)) & 1) << i
            self.bitpos += 1
        return value

    def align_byte(self):
        self.bitpos = (self.bitpos + 7) & ~7

    def read_bytes(self, n):
        if self.bitpos & 7:
            raise ValueError("Byte read requested while not byte-aligned")
        start = self.bitpos >> 3
        end = start + n
        if end > len(self.data):
            raise EOFError("Unexpected end while reading stored block")
        self.bitpos += n * 8
        return self.data[start:end]


def reverse_bits(code, n):
    out = 0
    for _ in range(n):
        out = (out << 1) | (code & 1)
        code >>= 1
    return out


def make_huffman(lengths):
    """Build canonical Huffman decoder; DEFLATE transmits code bits LSB-first."""
    max_bits = max(lengths, default=0)
    counts = [0] * (max_bits + 1)
    for n in lengths:
        if n:
            counts[n] += 1

    next_code = [0] * (max_bits + 1)
    code = 0
    for bits in range(1, max_bits + 1):
        code = (code + counts[bits - 1]) << 1
        next_code[bits] = code

    table = {}
    for symbol, n in enumerate(lengths):
        if n:
            c = next_code[n]
            next_code[n] += 1
            table[(n, reverse_bits(c, n))] = symbol
    return table, max_bits


def decode_symbol(reader, tree):
    table, max_bits = tree
    code = 0
    for n in range(1, max_bits + 1):
        code |= reader.read(1) << (n - 1)
        symbol = table.get((n, code))
        if symbol is not None:
            return symbol
    raise ValueError("Invalid Huffman code")


def fixed_trees():
    lit_lengths = ([8] * 144) + ([9] * 112) + ([7] * 24) + ([8] * 8)
    dist_lengths = [5] * 32
    return make_huffman(lit_lengths), make_huffman(dist_lengths)


def dynamic_trees(reader):
    hlit = reader.read(5) + 257
    hdist = reader.read(5) + 1
    hclen = reader.read(4) + 4

    code_lengths = [0] * 19
    for i in range(hclen):
        code_lengths[CODE_LENGTH_ORDER[i]] = reader.read(3)

    code_tree = make_huffman(code_lengths)
    lengths = []
    total = hlit + hdist
    while len(lengths) < total:
        sym = decode_symbol(reader, code_tree)
        if 0 <= sym <= 15:
            lengths.append(sym)
        elif sym == 16:
            if not lengths:
                raise ValueError("Repeat-previous code with no previous length")
            repeat = reader.read(2) + 3
            lengths.extend([lengths[-1]] * repeat)
        elif sym == 17:
            lengths.extend([0] * (reader.read(3) + 3))
        elif sym == 18:
            lengths.extend([0] * (reader.read(7) + 11))
        else:
            raise ValueError(f"Invalid code-length symbol {sym}")
        if len(lengths) > total:
            raise ValueError("Code-length repeat exceeds expected table size")

    return (
        make_huffman(lengths[:hlit]),
        make_huffman(lengths[hlit:]),
    )


def inflate_block(reader, lit_tree, dist_tree, history, collect_matches=False, show_literals=False):
    start_out = len(history)
    matches = []

    while True:
        sym = decode_symbol(reader, lit_tree)
        if sym < 256:
            history.append(sym)
        elif sym == 256:
            break
        elif 257 <= sym <= 285:
            idx = sym - 257
            length = LENGTH_BASE[idx] + reader.read(LENGTH_EXTRA[idx])
            dsym = decode_symbol(reader, dist_tree)
            if dsym >= 30:
                raise ValueError(f"Reserved distance symbol {dsym}")
            distance = DIST_BASE[dsym] + reader.read(DIST_EXTRA[dsym])
            if distance > len(history):
                raise ValueError(f"Distance {distance} exceeds available history ({len(history)} bytes). This stream may rely on a preset dictionary not present in the file.")
            match_pos = len(history)
            if collect_matches:
                preview = bytes(history[max(0, match_pos - distance) : match_pos - distance + min(length, 32)])
                matches.append((length, distance, preview))
            for _ in range(length):
                history.append(history[-distance])
        else:
            raise ValueError(f"Invalid literal/length symbol {sym}")

    # Include both literal bytes and bytes reconstructed from LZ77 matches.
    return len(history) - start_out, matches, bytes(history[start_out:]) if show_literals else b""


def inspect(data, raw=False, collect_matches=False, show_literals=False):
    if raw:
        deflate = data
        wrapper_info = "raw DEFLATE"
    else:
        if len(data) < 6:
            raise ValueError("Input too short to be a zlib stream")
        cmf, flg = data[0], data[1]
        if (cmf & 0x0F) != 8 or ((cmf << 8) | flg) % 31 != 0:
            raise ValueError("Not a valid zlib header. Try --raw if this is raw DEFLATE.")
        has_dict = bool(flg & 0x20)
        pos = 2
        dictionary_id = None
        if has_dict:
            if len(data) < 10:
                raise ValueError("Truncated zlib preset-dictionary header")
            dictionary_id = int.from_bytes(data[2:6], "big")
            pos = 6
        if len(data) < pos + 4:
            raise ValueError("Truncated zlib stream")
        deflate = data[pos:-4]
        wrapper_info = f"zlib wrapper (CMF=0x{cmf:02X}, FLG=0x{flg:02X})"
        if has_dict:
            print(f"Preset dictionary required: Adler-32 ID 0x{dictionary_id:08X}")
            print("Block parsing can still proceed, but match expansion needs that dictionary.")
        expected_adler = int.from_bytes(data[-4:], "big")
        print(f"Zlib Adler-32 trailer: 0x{expected_adler:08X}")

    print(f"Format: {wrapper_info}")
    print(f"Input file: {len(data):,} bytes; DEFLATE payload: {len(deflate):,} bytes")

    reader = BitReader(deflate)
    history = bytearray()
    block_index = 0
    total_uncompressed = 0
    fixed = fixed_trees()

    while True:
        block_start = reader.bitpos
        final = reader.read(1)
        btype = reader.read(2)
        block_index += 1
        type_name = {0: "Stored", 1: "Fixed Huffman", 2: "Dynamic Huffman", 3: "Reserved"}[btype]

        matches = []
        literals = b""
        if btype == 0:
            reader.align_byte()
            length = reader.read(16)
            nlength = reader.read(16)
            if (length ^ 0xFFFF) != nlength:
                raise ValueError(f"Stored block LEN/NLEN mismatch in block {block_index}")
            payload = reader.read_bytes(length)
            history.extend(payload)
            uncompressed = length
            if show_literals:
                literals = payload
        elif btype == 1:
            uncompressed, matches, literals = inflate_block(reader, fixed[0], fixed[1], history, collect_matches, show_literals)
        elif btype == 2:
            lit_tree, dist_tree = dynamic_trees(reader)
            uncompressed, matches, literals = inflate_block(reader, lit_tree, dist_tree, history, collect_matches, show_literals)
        else:
            raise ValueError(f"Reserved BTYPE=3 in block {block_index}")

        block_end = reader.bitpos
        total_uncompressed += uncompressed
        bits = block_end - block_start
        print(f"\nBlock {block_index:4}: final={final}  type={type_name:<14} input={uncompressed:>9,} bytes  deflate={bits:>9,} bits ({(bits + 7) // 8:>7,} bytes rounded)")

        if collect_matches:
            match_bytes = sum(m[0] for m in matches)
            print(f"  LZ77 matches: {len(matches):,}; bytes reproduced by matches: {match_bytes:,}")
            for length, distance, preview in matches[:30]:
                printable = "".join(chr(c) if 32 <= c < 127 else "." for c in preview)
                print(f"    length={length:3} distance={distance:5}  source-preview={printable!r}")
            if len(matches) > 30:
                print(f"    ... {len(matches) - 30:,} more matches")

        if show_literals and literals:
            preview = "".join(chr(c) if 32 <= c < 127 else "." for c in literals[:160])
            print(f"  Decompressed bytes (first 160): {preview!r}")

        if final:
            break

    consumed = reader.bitpos
    print(f"\nBlocks: {block_index}; total decompressed bytes: {total_uncompressed:,}")
    print(f"DEFLATE bits consumed: {consumed:,} / {len(deflate) * 8:,}")
    if consumed < len(deflate) * 8:
        print(f"Trailing bytes/bits after final block: {len(deflate) * 8 - consumed:,} bits")

    if not raw:
        try:
            # Verify ordinary zlib streams. Preset-dictionary streams need the dictionary.
            if not (data[1] & 0x20):
                decoded = zlib.decompress(data)
                print(f"zlib verification: OK ({len(decoded):,} decompressed bytes)")
        except zlib.error as e:
            print(f"zlib verification failed: {e}")


def main():
    parser = argparse.ArgumentParser(description="Inspect DEFLATE blocks and LZ77 matches.")
    parser.add_argument("file", type=Path)
    parser.add_argument("--raw", action="store_true", help="Treat file as raw DEFLATE, without zlib wrapper")
    parser.add_argument("--matches", action="store_true", help="List LZ77 length/distance matches")
    parser.add_argument("--show-literals", action="store_true", help="Show a short preview of reconstructed decompressed bytes per block")
    args = parser.parse_args()

    try:
        data = args.file.expanduser().read_bytes()
        inspect(data, raw=args.raw, collect_matches=args.matches, show_literals=args.show_literals)
    except (OSError, ValueError, EOFError) as e:
        print(f"Error: {e}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
