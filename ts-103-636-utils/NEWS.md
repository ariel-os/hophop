<!--
SPDX-FileCopyrightText: Copyright Christian Amsüss <chrysn@fsfe.org>, Silano Systems
SPDX-License-Identifier: MIT OR Apache-2.0
-->
# Changes in 0.0.2

* Added types for RD and network identifiers and channel numbers.
* Added parsing for MAC PDUs and security IEs.
* Added dissection for cluster beacons.
* Added traits to several types: defmt, PartialEq, minicbor en/-decoding.
* Aligned display of addresses to consistently use hexadecimal.
* Renamed Header to Message (with compatibility alias in place).
* Changed defmt output of IE types to be less verbose, following Display rather than Debug conventions
* Cleanup, documentation fixes
