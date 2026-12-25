// SPDX-License-Identifier: MIT
// The solar position and the site's clock (T-603). The formulas and constants
// are those of NOAA's solar calculator, step for step; see ArchVizSolar.h.

#include "ArchVizSolar.h"

#include "Misc/DateTime.h"

namespace
{
	double Sin(double Degrees) { return FMath::Sin(FMath::DegreesToRadians(Degrees)); }
	double Cos(double Degrees) { return FMath::Cos(FMath::DegreesToRadians(Degrees)); }
	double Tan(double Degrees) { return FMath::Tan(FMath::DegreesToRadians(Degrees)); }

	double JulianDay(int32 Year, int32 Month, int32 Day)
	{
		if (Month <= 2)
		{
			Year -= 1;
			Month += 12;
		}
		const double A = FMath::FloorToDouble(Year / 100.0);
		const double B = 2 - A + FMath::FloorToDouble(A / 4);
		return FMath::FloorToDouble(365.25 * (Year + 4716)) + FMath::FloorToDouble(30.6001 * (Month + 1)) + Day + B -
			1524.5;
	}

	double MeanLongitude(double T)
	{
		const double L = FMath::Fmod(280.46646 + T * (36000.76983 + T * 0.0003032), 360.0);
		return L < 0 ? L + 360 : L;
	}

	double MeanAnomaly(double T)
	{
		return 357.52911 + T * (35999.05029 - 0.0001537 * T);
	}

	double Obliquity(double T)
	{
		const double Seconds = 21.448 - T * (46.8150 + T * (0.00059 - T * 0.001813));
		return 23 + (26 + Seconds / 60) / 60 + 0.00256 * Cos(125.04 - 1934.136 * T);
	}

	double Declination(double T)
	{
		const double M = MeanAnomaly(T);
		const double Center = Sin(M) * (1.914602 - T * (0.004817 + 0.000014 * T)) +
			Sin(2 * M) * (0.019993 - 0.000101 * T) + Sin(3 * M) * 0.000289;
		const double Apparent = MeanLongitude(T) + Center - 0.00569 - 0.00478 * Sin(125.04 - 1934.136 * T);
		return FMath::RadiansToDegrees(FMath::Asin(Sin(Obliquity(T)) * Sin(Apparent)));
	}

	/** In minutes of time. */
	double EquationOfTime(double T)
	{
		const double L = MeanLongitude(T);
		const double M = MeanAnomaly(T);
		const double E = 0.016708634 - T * (0.000042037 + 0.0000001267 * T);
		double Y = Tan(Obliquity(T) / 2);
		Y *= Y;
		const double Radians = Y * Sin(2 * L) - 2 * E * Sin(M) + 4 * E * Y * Sin(M) * Cos(2 * L) -
			0.5 * Y * Y * Sin(4 * L) - 1.25 * E * E * Sin(2 * M);
		return FMath::RadiansToDegrees(Radians) * 4;
	}

	/** In degrees, to add to the elevation. */
	double Refraction(double Elevation)
	{
		if (Elevation > 85)
		{
			return 0;
		}
		const double Te = Tan(Elevation);
		double Seconds;
		if (Elevation > 5)
		{
			Seconds = 58.1 / Te - 0.07 / (Te * Te * Te) + 0.000086 / (Te * Te * Te * Te * Te);
		}
		else if (Elevation > -0.575)
		{
			Seconds = 1735 + Elevation * (-518.2 + Elevation * (103.4 + Elevation * (-12.79 + Elevation * 0.711)));
		}
		else
		{
			Seconds = -20.774 / Te;
		}
		return Seconds / 3600;
	}

	/** The day of the month of the `Nth` Sunday, or of the last with `Nth` 0. */
	int32 Sunday(int32 Year, int32 Month, int32 Nth)
	{
		const auto IsSunday = [&](int32 Day) {
			return FDateTime(Year, Month, Day).GetDayOfWeek() == EDayOfWeek::Sunday;
		};
		if (Nth == 0)
		{
			int32 Day = FDateTime::DaysInMonth(Year, Month);
			while (!IsSunday(Day))
			{
				--Day;
			}
			return Day;
		}
		int32 Day = 1;
		while (!IsSunday(Day))
		{
			++Day;
		}
		return Day + 7 * (Nth - 1);
	}

	const TCHAR* const Months[] = { TEXT("Jan"), TEXT("Feb"), TEXT("Mar"), TEXT("Apr"), TEXT("May"), TEXT("Jun"),
		TEXT("Jul"), TEXT("Aug"), TEXT("Sep"), TEXT("Oct"), TEXT("Nov"), TEXT("Dec") };
}

namespace ArchViz
{
	FSolar SolarPosition(double Latitude, double Longitude, int32 OffsetMinutes, int32 Year, int32 Month, int32 Day,
		double Minutes)
	{
		const double Zone = OffsetMinutes / 60.0;
		const double T = (JulianDay(Year, Month, Day) + Minutes / 1440 - Zone / 24 - 2451545.0) / 36525;
		const double Theta = Declination(T);

		double TrueSolar = Minutes + EquationOfTime(T) + 4 * Longitude - 60 * Zone;
		while (TrueSolar > 1440)
		{
			TrueSolar -= 1440;
		}
		double HourAngle = TrueSolar / 4 - 180;
		if (HourAngle < -180)
		{
			HourAngle += 360;
		}
		const double CosZenith = FMath::Clamp(
			Sin(Latitude) * Sin(Theta) + Cos(Latitude) * Cos(Theta) * Cos(HourAngle), -1.0, 1.0);
		const double Zenith = FMath::RadiansToDegrees(FMath::Acos(CosZenith));

		double Azimuth = Latitude > 0 ? 180 : 0;
		const double Denominator = Cos(Latitude) * Sin(Zenith);
		if (FMath::Abs(Denominator) > 0.001)
		{
			const double Cosine =
				FMath::Clamp((Sin(Latitude) * Cos(Zenith) - Sin(Theta)) / Denominator, -1.0, 1.0);
			Azimuth = 180 - FMath::RadiansToDegrees(FMath::Acos(Cosine));
			if (HourAngle > 0)
			{
				Azimuth = -Azimuth;
			}
		}
		if (Azimuth < 0)
		{
			Azimuth += 360;
		}
		const double Height = 90 - Zenith;
		return { Azimuth, Height + Refraction(Height) };
	}

	bool DaylightSavingOn(EDaylightSaving Saving, int32 Year, int32 Month, int32 Day, double Minutes,
		int32 OffsetMinutes)
	{
		// The minutes of the clock at which the change comes, on its two days.
		int32 StartMonth = 3, StartDay, EndMonth, EndDay;
		double StartAt, EndAt;
		if (Saving == EDaylightSaving::UsCanada)
		{
			EndMonth = 11;
			StartDay = Sunday(Year, StartMonth, 2);
			EndDay = Sunday(Year, EndMonth, 1);
			StartAt = EndAt = 120;
		}
		else if (Saving == EDaylightSaving::Eu)
		{
			EndMonth = 10;
			StartDay = Sunday(Year, StartMonth, 0);
			EndDay = Sunday(Year, EndMonth, 0);
			// 1:00 UTC, read on standard time before and on summer time after.
			StartAt = 60 + OffsetMinutes;
			EndAt = 120 + OffsetMinutes;
		}
		else
		{
			return false;
		}
		const auto Before = [&](int32 AtMonth, int32 AtDay, double At) {
			return Month != AtMonth ? Month < AtMonth : Day != AtDay ? Day < AtDay : Minutes < At;
		};
		return !Before(StartMonth, StartDay, StartAt) && Before(EndMonth, EndDay, EndAt);
	}

	void MonthAndDay(int32 DayOfYear, int32& Month, int32& Day)
	{
		const FDateTime Date = FDateTime(ClockYear, 1, 1) + FTimespan::FromDays(DayOfYear);
		Month = Date.GetMonth();
		Day = Date.GetDay();
	}

	int32 DayOfYear(int32 Month, int32 Day)
	{
		return FDateTime(ClockYear, Month, Day).GetDayOfYear() - 1;
	}

	FSun SunAtClock(const FSite& Site, int32 OfYear, double Minutes)
	{
		int32 Month, Day;
		MonthAndDay(OfYear, Month, Day);
		const bool bSummer =
			DaylightSavingOn(Site.Saving, ClockYear, Month, Day, Minutes, Site.OffsetMinutes);
		const FSolar At = SolarPosition(Site.Latitude, Site.Longitude, Site.OffsetMinutes + (bSummer ? 60 : 0),
			ClockYear, Month, Day, Minutes);
		const double Bearing = FMath::Fmod(At.Azimuth - Site.NorthBearing, 360.0);
		return { Bearing < 0 ? Bearing + 360 : Bearing, At.Elevation };
	}

	FString DateText(int32 OfYear)
	{
		int32 Month, Day;
		MonthAndDay(OfYear, Month, Day);
		return FString::Printf(TEXT("%s %d"), Months[Month - 1], Day);
	}

	FString TimeText(double Minutes)
	{
		const int32 Whole = FMath::Clamp(FMath::FloorToInt32(Minutes), 0, 1439);
		const int32 Hour = Whole / 60 % 12;
		return FString::Printf(TEXT("%d:%02d %s"), Hour == 0 ? 12 : Hour, Whole % 60,
			Whole < 720 ? TEXT("am") : TEXT("pm"));
	}

	FString ClockText(int32 OfYear, double Minutes)
	{
		return DateText(OfYear) + TEXT(", ") + TimeText(Minutes);
	}

	FString SiteText(const FSite& Site)
	{
		return FString::Printf(TEXT("%.2f\u00B0 %s, %.2f\u00B0 %s"), FMath::Abs(Site.Latitude),
			Site.Latitude < 0 ? TEXT("S") : TEXT("N"), FMath::Abs(Site.Longitude),
			Site.Longitude < 0 ? TEXT("W") : TEXT("E"));
	}
}
