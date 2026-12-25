// SPDX-License-Identifier: MIT
// Where the sun is at a time of day at a site (T-603, spec 12.4): the method
// of NOAA's Global Monitoring Laboratory solar calculator
// (https://gml.noaa.gov/grad/solcalc/, script main.js), after J. Meeus,
// "Astronomical Algorithms", with its correction for refraction.

#pragma once

#include "ArchVizScenePackage.h"
#include "ArchVizSun.h"
#include "CoreMinimal.h"

namespace ArchViz
{
	/** The year every date is of: not a leap year, so day 0 to 364 names a month and day (Q-436 6). */
	constexpr int32 ClockYear = 2026;

	/** Degrees; the azimuth clockwise from true north, the elevation as seen, with refraction. */
	struct FSolar
	{
		double Azimuth = 0;
		double Elevation = 0;
	};

	/** `Minutes` after midnight on a clock `OffsetMinutes` ahead of UTC, latitude north and longitude east positive. */
	FSolar SolarPosition(double Latitude, double Longitude, int32 OffsetMinutes, int32 Year, int32 Month, int32 Day,
		double Minutes);

	/**
	 * Whether the clock is an hour ahead of standard time when it reads
	 * `Minutes` on that date, where standard time is `OffsetMinutes` ahead of
	 * UTC. US/Canada: from 2:00 on the second Sunday of March to 2:00 on the
	 * first Sunday of November. EU: from 1:00 UTC on the last Sunday of March to
	 * 1:00 UTC on the last Sunday of October.
	 */
	bool DaylightSavingOn(EDaylightSaving Saving, int32 Year, int32 Month, int32 Day, double Minutes,
		int32 OffsetMinutes);

	/** The month and day of day `DayOfYear`, 0 being January 1 of ClockYear. */
	void MonthAndDay(int32 DayOfYear, int32& Month, int32& Day);
	int32 DayOfYear(int32 Month, int32 Day);

	/**
	 * The sun of the site's clock on a day of ClockYear: the bearing clockwise
	 * from the top of the plan, the elevation not clamped.
	 */
	FSun SunAtClock(const FSite& Site, int32 DayOfYear, double Minutes);

	/** "Dec 21, 3:10 pm". */
	FString ClockText(int32 DayOfYear, double Minutes);
	/** "Dec 21". */
	FString DateText(int32 DayOfYear);
	/** "3:10 pm". */
	FString TimeText(double Minutes);
	/** "41.88° N, 87.63° W". */
	FString SiteText(const FSite& Site);
}
