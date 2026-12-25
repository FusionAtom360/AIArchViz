// SPDX-License-Identifier: MIT
// The sun the viewer moves with T (T-565, spec 12.4).

#include "ArchVizSun.h"

#include "ArchVizPawn.h"
#include "ArchVizSolar.h"
#include "ArchVizViewer.h"
#include "GameFramework/PlayerController.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"

namespace
{
	constexpr double LowestSun = -18;
	constexpr double HighestSun = 90;
	/** The roll of the template's sun, which turning it keeps (T-405b). */
	constexpr double SunRoll = 112.360672;
	/** Degrees of sun for a unit of the mouse's axis. */
	constexpr double SunPerMouse = 0.5;
	/** Shift turns the sun by this part of that. */
	constexpr double SlowSun = 0.2;
	/** Seconds the line stays after T is let go. */
	constexpr float SunLineStays = 2;
	/** Minutes of the clock for a unit of the mouse's axis; Shift takes a fifth. */
	constexpr double MinutesPerMouse = 2;
	/** T let go within this many seconds, with nothing moved, is a tap. */
	constexpr float TapSeconds = 0.25f;
	/** Mouse units under this are the hand's, not a move, for a tap. */
	constexpr float TapMouse = 1;
}

bool AArchVizViewer::HasSun() const
{
	return Sky.Num() > 0;
}

void AArchVizViewer::SetSun(double Bearing, double Elevation)
{
	if (!HasSun())
	{
		return;
	}
	Bearing = FMath::Fmod(Bearing, 360.0);
	SunAt.Bearing = Bearing < 0 ? Bearing + 360 : Bearing;
	SunAt.Elevation = FMath::Clamp(Elevation, LowestSun, HighestSun);
	// The light travels away from the sun. A bearing clockwise from plan +Y is,
	// with the plan's (x, y) the world's (x, -y), a yaw 90 degrees ahead of it.
	Sky[0]->SetActorRotation(FRotator(-SunAt.Elevation, SunAt.Bearing + 90, SunRoll));
}

void AArchVizViewer::SetSunMode(ArchViz::ESunMode InMode)
{
	if (InMode == Mode || !HasSun())
	{
		return;
	}
	Mode = InMode;
	bClockSet = false;
	ApplyClock();
}

void AArchVizViewer::SetClock(int32 InDay, double InMinutes)
{
	if (Mode != ArchViz::ESunMode::Clock || !HasSite())
	{
		return;
	}
	Day = (InDay % 365 + 365) % 365;
	Minutes = FMath::Clamp(InMinutes, 0.0, 1439.0);
	bClockSet = true;
	ApplyClock();
}

void AArchVizViewer::ResetClock()
{
	bClockSet = false;
	ApplyClock();
}

ArchViz::FSun AArchVizViewer::ClockSun() const
{
	return HasSite() ? ArchViz::SunAtClock(*Result.Scene.Site, Day, Minutes) : SunAt;
}

void AArchVizViewer::ApplyClock()
{
	if (Mode != ArchViz::ESunMode::Clock || !HasSite())
	{
		return;
	}
	if (!bClockSet)
	{
		Day = ArchViz::DayOfYear(Result.Scene.Site->Month, Result.Scene.Site->Day);
		Minutes = 720;
		bClockSet = true;
	}
	const ArchViz::FSun At = ClockSun();
	SetSun(At.Bearing, At.Elevation);
}

void AArchVizViewer::StartSun()
{
	FString Given;
	if (FParse::Value(FCommandLine::Get(), TEXT("ArchVizSun="), Given, false))
	{
		FString Bearing, Elevation;
		if (Given.Split(TEXT(","), &Bearing, &Elevation) && Bearing.IsNumeric() && Elevation.IsNumeric())
		{
			SunAt = { FCString::Atod(*Bearing), FCString::Atod(*Elevation) };
		}
		else
		{
			UE_LOG(LogTemp, Warning, TEXT("-ArchVizSun=%s is not <bearing>,<elevation>"), *Given);
		}
	}
	SetSun(SunAt.Bearing, SunAt.Elevation);
}

bool AArchVizPawn::SunHeld() const
{
	const APlayerController* Player = Cast<APlayerController>(GetController());
	return !bMenuOpen && !Waiting() && Player && Player->IsInputKeyDown(EKeys::T);
}

bool AArchVizPawn::SunScrubs() const
{
	return Viewer && Viewer->HasSun() &&
		(Viewer->SunMode() == ArchViz::ESunMode::Direction || Viewer->HasSite());
}

void AArchVizPawn::SunKeyDown()
{
	bTapping = !bMenuOpen && !Waiting();
	SunKeyFor = 0;
	SunMoved = 0;
}

void AArchVizPawn::SunKeyUp()
{
	const bool bTap = bTapping && SunKeyFor < TapSeconds && SunMoved < TapMouse;
	bTapping = false;
	if (bTap && !bMenuOpen && !Waiting() && Viewer && Viewer->HasSun())
	{
		SetSunMode(Viewer->SunMode() == ArchViz::ESunMode::Clock ? ArchViz::ESunMode::Direction
																   : ArchViz::ESunMode::Clock);
		// The line says which mode it is now, for as long as after a hold.
		Say(FString());
		SunLineFor = SunLineStays;
		WriteSunLine();
	}
}

void AArchVizPawn::SunKeyHeld(float DeltaSeconds)
{
	SunKeyFor += DeltaSeconds;
}

void AArchVizPawn::SetSunMode(ArchViz::ESunMode Mode)
{
	if (Viewer)
	{
		Viewer->SetSunMode(Mode);
	}
}

void AArchVizPawn::SetClock(int32 Day, double Minutes)
{
	if (Viewer)
	{
		Viewer->SetClock(Day, Minutes);
	}
}

void AArchVizPawn::SunMouse(float Right, float Up, bool bSlow)
{
	if (!Viewer || !Viewer->HasSun() || (Right == 0 && Up == 0))
	{
		return;
	}
	SunMoved += FMath::Abs(Right) + FMath::Abs(Up);
	if (Viewer->SunMode() == ArchViz::ESunMode::Clock)
	{
		// The mouse scrubs the time of day; up and down do nothing.
		const double PerMouse = bSlow ? MinutesPerMouse * SlowSun : MinutesPerMouse;
		Viewer->SetClock(Viewer->ClockDay(), Viewer->ClockMinutes() + Right * PerMouse);
		return;
	}
	const double Degrees = bSlow ? SunPerMouse * SlowSun : SunPerMouse;
	const ArchViz::FSun& At = Viewer->Sun();
	Viewer->SetSun(At.Bearing + Right * Degrees, At.Elevation + Up * Degrees);
}

void AArchVizPawn::SunWheel(int32 Clicks)
{
	SunMoved += TapMouse;
	if (Viewer && Viewer->SunMode() == ArchViz::ESunMode::Clock)
	{
		// A day for each click.
		Viewer->SetClock(Viewer->ClockDay() + Clicks, Viewer->ClockMinutes());
	}
	else if (Viewer)
	{
		Viewer->SetSun(Viewer->Sun().Bearing, Viewer->Sun().Elevation + Clicks);
	}
}

void AArchVizPawn::SunReset()
{
	SunMoved += TapMouse;
	if (Viewer && Viewer->SunMode() == ArchViz::ESunMode::Clock)
	{
		Viewer->ResetClock();
	}
	else if (Viewer)
	{
		const ArchViz::FSun Default;
		Viewer->SetSun(Default.Bearing, Default.Elevation);
	}
}

void AArchVizPawn::UpdateSunLine(bool bHeld, float DeltaSeconds)
{
	// T is a key like the others: pressing it takes the last line away.
	if (bHeld && !bSunKey)
	{
		Say(FString());
	}
	bSunKey = bHeld;
	bSunTurning = bHeld && SunScrubs();
	SunLineFor = bHeld ? SunLineStays : SunLineFor - DeltaSeconds;
	WriteSunLine();
}

void AArchVizPawn::WriteSunLine()
{
	if (!Viewer || SunLineFor <= 0)
	{
		SunLine.Empty();
	}
	else if (!Viewer->HasSun())
	{
		SunLine = TEXT("Sun: off, no sky (-ArchVizNoSky)");
	}
	else if (Viewer->SunMode() == ArchViz::ESunMode::Clock)
	{
		SunLine = Viewer->HasSite() ? ArchViz::ClockText(Viewer->ClockDay(), Viewer->ClockMinutes())
									: FString(TEXT("Sun by date and time needs a site"));
	}
	else
	{
		SunLine = FString::Printf(TEXT("Sun: bearing %d\u00B0, elevation %d\u00B0 (plan-relative)"),
			FMath::RoundToInt32(Viewer->Sun().Bearing) % 360, FMath::RoundToInt32(Viewer->Sun().Elevation));
	}
}
