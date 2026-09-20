"""Reproduce URL hash matches from the user's TagInfo screenshot. No device access."""
import hashlib

uri = b"www.hihonor.com/global/support/magic_link_welcome/"
expected = [
    "b66a539d7ea3d602cbcaece73efc5425aa63fc64148a90a45921858469416021",
    "af907a57bba1417830a7565502859b2e38ba2b273cadeb4db80c379b6a55163d",
    "053678c0029e44789ef79b4980fdb2db33975061d3c064f0f22af1746d38715a",
    "43b13191764fc1a655ac9c6c6b5b00aac7a117999142b7dae94469a3885220a2",
]
for part, digest in zip([uri[:9], uri[9:25], uri[25:41], uri[41:]], expected):
    assert hashlib.sha256(part).hexdigest() == digest
    print(f"Matched {part!r}: {digest}")
assert 0x6d * 8 == 872
assert 55 + 3 + len(b"application/vnd.huawei.handoff.ndefmsg") + 44 == 140
print("Four driver constants match URI chunks; CC capacity and message lengths agree.")
