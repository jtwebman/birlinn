"""Offline tests for the Android measurement and UI parsers."""
import unittest

import benchmark as bench


def latency(times, period=16_666_667):
    return str(period) + "\n" + "".join(f"10\t{t}\t11\n" for t in times)


class BenchmarkTests(unittest.TestCase):
    def test_only_cold_lab_starts_count(self):
        output = f"Status: ok\nLaunchState: COLD\nActivity: {bench.ACTIVITY}\nTotalTime: 187\n"
        self.assertEqual(bench.cold_start(output), 187)
        for invalid in (output.replace("COLD", "WARM"), output.replace("187", "0"),
                        output.replace(bench.ACTIVITY, "com.android.systemui/PackageUpdateActivity")):
            with self.assertRaises(ValueError):
                bench.cold_start(invalid)
        self.assertEqual(bench.memory_kib("TOTAL PSS:  100122    TOTAL RSS: 150230"), 100122)
        with self.assertRaises(ValueError):
            bench.memory_kib("TOTAL RSS: 150230")

    def test_alternate_activity_requires_its_own_launch_and_layer(self):
        activity = "dev.test.books/.MainActivity"
        output = f"Status: ok\nActivity: {activity}\nLaunchState: COLD\nTotalTime: 152"
        self.assertEqual(bench.cold_start(output, activity), 152)
        with self.assertRaises(ValueError):
            bench.cold_start(output)
        device = bench.Device("test", activity)
        self.assertIn(activity, device.focus_check)
        full = "dev.test.books/dev.test.books.MainActivity"
        self.assertIn(full, device.focus_check)
        layer = f"123 SurfaceView[{full}](BLAST)#2"
        self.assertEqual(bench.surface(layer, full), "'" + layer + "'")

    def test_exact_lab_layer(self):
        name = f"abc123 SurfaceView[{bench.ACTIVITY}](BLAST)#24"
        other = name.replace(bench.PACKAGE, "another.package")
        layers = other + "\nRequestedLayerState{" + name + " parentId=22}"
        self.assertEqual(bench.surface(layers), "'" + name + "'")
        for ambiguous in (other, layers + "\n" + name):
            with self.assertRaises(ValueError):
                bench.surface(ambiguous)

    def test_actual_present_times_exclude_stale_duplicate_and_pending_frames(self):
        period = 16_666_667
        times = [1_000_000_000 + i * period for i in range(50) if i != 35]
        output = latency([1, 0, *times, times[-1], 2**63 - 1])
        refresh, samples = bench.intervals(latency([1]), output)
        self.assertEqual(refresh, period)
        self.assertEqual(sum(samples), 29 * period)
        self.assertEqual(samples.count(period * 2), 1)
        self.assertEqual(samples.count(period), 27)
        for invalid in (latency([1]), latency(times[-3:]), latency(times, period // 2), ""):
            with self.assertRaises(ValueError):
                bench.intervals(latency([1]), invalid)

    def test_visible_tiles_exclude_offscreen_and_other_apps(self):
        def tile(name, rect, package=bench.PACKAGE):
            return (f'<node package="{package}" class="android.widget.ToggleButton" '
                    f'content-desc="{name}" bounds="{rect}"/>')

        nodes = bench.controls("<hierarchy>" + tile("1", "[0,0][0,0]")
                               + tile("2", "[0,0][50,50]", "another.package")
                               + tile("١٢", "[10,20][110,220]") + "</hierarchy>UI dumped")
        self.assertEqual(bench.visible_tiles(nodes), {12: (10, 20, 110, 220)})
        with self.assertRaises(ValueError):
            bench.visible_tiles({})


if __name__ == "__main__":
    unittest.main()
