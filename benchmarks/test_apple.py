import unittest
from unittest import mock

import apple

# xctrace writes each repeated value once with an id and refers back to it.
TRACE = """<trace-query-result><node><schema name="activity-monitor-process-live">
<col><mnemonic>process</mnemonic></col><col><mnemonic>responsible-process</mnemonic></col>
<col><mnemonic>memory-physical-footprint</mnemonic></col></schema>
<row><process id="1" fmt="benchbooks (2759)"><pid id="2">2759</pid></process>
<process id="3" fmt="launchd (1)"/><size-in-bytes id="4" fmt="48.80 MiB">51170000</size-in-bytes></row>
<row><process id="5" fmt="WebContent (2801)"/><process ref="1"/><size-in-bytes ref="4"/></row>
</node></trace-query-result>"""


class Runner(unittest.TestCase):
    def test_table_resolves_refs(self):
        with mock.patch("subprocess.check_output", return_value=TRACE.encode()):
            rows = apple.table("unused.trace", "activity-monitor-process-live")
        self.assertEqual([r["responsible-process"][1] for r in rows], ["launchd (1)", "benchbooks (2759)"])
        self.assertEqual(rows[1]["memory-physical-footprint"][0], "51170000")
        self.assertEqual([apple.pid_of(r["process"][1]) for r in rows], [2759, 2801])

    def test_rounds_rotate_then_reverse(self):
        self.assertEqual(list(apple.rounds(["a", "b", "c"], 4)),
                         [["a", "b", "c"], ["b", "c", "a"], ["b", "a", "c"], ["c", "b", "a"]])


if __name__ == "__main__":
    unittest.main()
