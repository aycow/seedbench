#include "monitor_ramp.hpp"
#include <cassert>
#include <cmath>

int main() {
    MonitorRamp r;
    r.set(1);
    for (int i = 1; i <= 480; ++i) {
        r.set(1); // reading an unchanged slider must not restart the ramp
        assert(std::abs(r.next() - i / 480.) < 1e-10);
    }
    r.set(0);
    for (int i = 0; i < 240; ++i) r.next();
    r.set(0.75);
    assert(std::abs(r.next() - (0.5 + 0.25/480)) < 1e-10);
    r.reset(0);
    assert(r.next() == 0);
}
