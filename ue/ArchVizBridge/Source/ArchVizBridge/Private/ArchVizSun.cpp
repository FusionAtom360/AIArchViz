// SPDX-License-Identifier: MIT
// The sun the viewer moves with T (T-565, spec 12.4).

#include "ArchVizSun.h"

#include "ArchVizPawn.h"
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

void AArchVizPawn::SunMouse(float Right, float Up, bool bSlow)
{
	if (!Viewer || !Viewer->HasSun() || (Right == 0 && Up == 0))
	{
		return;
	}
	const double Degrees = bSlow ? SunPerMouse * SlowSun : SunPerMouse;
	const ArchViz::FSun& At = Viewer->Sun();
	Viewer->SetSun(At.Bearing + Right * Degrees, At.Elevation + Up * Degrees);
}

void AArchVizPawn::SunWheel(int32 Clicks)
{
	if (Viewer)
	{
		Viewer->SetSun(Viewer->Sun().Bearing, Viewer->Sun().Elevation + Clicks);
	}
}

void AArchVizPawn::SunReset()
{
	if (Viewer)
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
	bSunTurning = bHeld && Viewer && Viewer->HasSun();
	SunLineFor = bHeld ? SunLineStays : SunLineFor - DeltaSeconds;
	if (!Viewer || SunLineFor <= 0)
	{
		SunLine.Empty();
	}
	else if (!Viewer->HasSun())
	{
		SunLine = TEXT("Sun: off, no sky (-ArchVizNoSky)");
	}
	else
	{
		SunLine = FString::Printf(TEXT("Sun: bearing %d\u00B0, elevation %d\u00B0 (plan-relative)"),
			FMath::RoundToInt32(Viewer->Sun().Bearing) % 360, FMath::RoundToInt32(Viewer->Sun().Elevation));
	}
}
