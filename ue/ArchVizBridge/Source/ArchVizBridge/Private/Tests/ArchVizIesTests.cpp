// SPDX-License-Identifier: MIT
// IES profiles (T-643, spec 12.4): the reader, and a light that takes its
// package's profile without losing its lumens.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "ArchVizIes.h"
#include "ArchVizQuadGlb.h"
#include "ArchVizSeal.h"
#include "Components/PointLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "Engine/TextureLightProfile.h"

using namespace ArchViz::Tests::Interaction;
using ArchViz::Tests::Seal;
using ArchViz::Tests::TetrahedronGlb;

namespace
{
	/** A downlight: 1000 cd straight down, nothing sideways or above. */
	const TCHAR* const Downlight = TEXT("IESNA:LM-63-2002\r\n[TEST] made for this test\r\nTILT=NONE\r\n")
		TEXT("1 700 1 3 1 1 2 0 0 0\r\n1 1 9\r\n0 45 90\r\n0\r\n1000 400 0\r\n");

	/** The same as 64 letters, the name of the profile file. */
	const TCHAR* const Name = TEXT("1111111111111111111111111111111111111111111111111111111111111111");

	TArray<uint8> Utf8(const FString& Text)
	{
		const FTCHARToUTF8 Converted(*Text);
		return TArray<uint8>(reinterpret_cast<const uint8*>(Converted.Get()), Converted.Length());
	}

	FString ProfilePath()
	{
		return FString::Printf(TEXT("assets/%s.ies"), Name);
	}

	/** A spot fixture whose light names the profile, turned once. */
	FString ProfiledScene()
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"n\"},\"fiducials\":[],\"elements\":[")
			TEXT("{\"id\":\"can\",\"kind\":\"occurrence\",\"label\":\"EQ-001\",\"mesh\":\"assets/e1.glb\",")
			TEXT("\"translation\":[0,0,2000000000]}],")
			TEXT("\"lights\":[{\"id\":\"can\",\"kind\":\"spot\",\"lumens\":700,\"kelvin\":3000,")
			TEXT("\"position\":[0,0,2000000000],\"quarter_turns\":1,")
			TEXT("\"ies\":{\"asset\":\"a\",\"content_hash\":\"sha256:%s\"}}],\"materials\":[]}"),
			Name);
	}

	/** The package; without a profile file when `Profile` is empty. */
	bool WriteProfiled(const FString& Profile)
	{
		IFileManager::Get().DeleteDirectory(*PackageDir(), false, true);
		return FFileHelper::SaveStringToFile(ProfiledScene(), *(PackageDir() / TEXT("scene.json")),
				   FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) &&
			FFileHelper::SaveArrayToFile(TetrahedronGlb(), *(PackageDir() / TEXT("assets/e1.glb"))) &&
			(Profile.IsEmpty() ||
				FFileHelper::SaveArrayToFile(Utf8(Profile), *(PackageDir() / ProfilePath()))) &&
			Seal(PackageDir());
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizIesReadTest, "ArchViz.IesRead", InteractionFlags)

bool FArchVizIesReadTest::RunTest(const FString&)
{
	ArchViz::FIesTable Table;
	FString Error;
	if (!TestTrue(TEXT("read"), ArchViz::ReadIes(Utf8(Downlight), Table, Error)))
	{
		return false;
	}
	TestEqual(TEXT("peak"), Table.Peak, 1000.0);
	TestEqual(TEXT("down"), Table.At(0, 0), 1000.0);
	TestEqual(TEXT("between"), Table.At(22.5, 200), 700.0);
	TestEqual(TEXT("above the file's angles"), Table.At(120, 0), 0.0);

	// Quadrant symmetry: 0 and 90 degrees round the axis, mirrored.
	TestTrue(TEXT("quadrants"), ArchViz::ReadIes(Utf8(TEXT("TILT=NONE\n1,700,2,2,2,1,2,0,0,0,1,1,9\n0 90\n")
		TEXT("0 90\n10 0\n20 0\nEND\n"))
		, Table, Error));
	TestEqual(TEXT("the multiplier"), Table.Peak, 40.0);
	for (const double H : { 0.0, 180.0, 360.0 })
	{
		TestEqual(TEXT("0 plane"), Table.At(0, H), 20.0);
	}
	TestEqual(TEXT("90 plane"), Table.At(0, 270), 40.0);

	const TPair<const TCHAR*, const TCHAR*> Bad[] = {
		{ TEXT("TILT=NONE"), TEXT("TILT=INCLUDE") },
		{ TEXT("1 700 1 3"), TEXT("1 700 0 3") },
		{ TEXT("3 1 1 2"), TEXT("3 0 1 2") },
		{ TEXT("3 1 1 2"), TEXT("99999999 1 1 2") },
		{ TEXT("3 1 1 2"), TEXT("3 1 2 2") },
		{ TEXT("0 45 90"), TEXT("0 90 45") },
		{ TEXT("0 45 90"), TEXT("0 45 80") },
		{ TEXT("1000 400 0"), TEXT("1000 400") },
		{ TEXT("1000 400 0"), TEXT("1000 x 0") },
		{ TEXT("1000 400 0"), TEXT("1000 -1 0") },
		{ TEXT("1000 400 0"), TEXT("0 0 0") },
		{ TEXT("1000 400 0"), TEXT("1000 400 0 7") },
	};
	for (const TPair<const TCHAR*, const TCHAR*>& Case : Bad)
	{
		const FString Text = FString(Downlight).Replace(Case.Key, Case.Value);
		TestFalse(Case.Value, ArchViz::ReadIes(Utf8(Text), Table, Error));
		TestFalse(Case.Value, Error.IsEmpty());
		TestNull(Case.Value, ArchViz::MakeIesTexture(Utf8(Text), Error));
	}
	TestFalse(TEXT("empty"), ArchViz::ReadIes(TArray<uint8>(), Table, Error));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizIesLightTest, "ArchViz.IesLight", InteractionFlags)

bool FArchVizIesLightTest::RunTest(const FString&)
{
	FString Error;
	{
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		if (!TestTrue(TEXT("package"), WriteProfiled(Downlight)) || !Open(*this, *Viewer))
		{
			return false;
		}
		const ArchViz::FLoadResult& Loaded = Viewer->Loaded();
		UPointLightComponent* Light = Cast<UPointLightComponent>(Loaded.Lights.FindRef(TEXT("can")));
		// A spot is a point light too, so ask for the exact class.
		if (!TestTrue(TEXT("a point light"), Light && Light->GetClass() == UPointLightComponent::StaticClass()))
		{
			return false;
		}
		TestEqual(TEXT("lumens"), Light->Intensity, 700.0f);
		TestEqual(TEXT("units"), Light->IntensityUnits, ELightUnits::Lumens);
		TestFalse(TEXT("not the file's brightness"), Light->bUseIESBrightness);
		const UTextureLightProfile* Profile = Light->IESTexture;
		if (!TestNotNull(TEXT("profile"), Profile))
		{
			return false;
		}
		// The share of the sphere the profile lights, turned back: for 1000,
		// 400, 0 at 0, 45, 90 degrees, linear between, that is 1.952
		// steradians, so 4 pi over it is 6.44.
		TestTrue(TEXT("multiplier"), FMath::IsNearlyEqual(Profile->TextureMultiplier, 6.44f, 0.05f));
		TestTrue(TEXT("aims down"), Light->GetForwardVector().Equals(FVector(0, 0, -1), 1e-4));
		// Turned once counterclockwise, the 0 degree plane points north.
		TestTrue(TEXT("0 plane"), (-Light->GetRightVector()).Equals(FVector(0, -1, 0), 1e-4));
		TestFalse(TEXT("not listed"), Loaded.Proposed.ContainsByPredicate(
			[](const FString& Line) { return Line.Contains(TEXT("IES")); }));

		// The same file: taken from the scene on screen, not read again.
		TestTrue(TEXT("reload"), Viewer->Reload(Error));
		const UPointLightComponent* Again = Cast<UPointLightComponent>(Viewer->Loaded().Lights.FindRef(TEXT("can")));
		TestTrue(TEXT("kept"), Again && Again->IESTexture == Profile);
		TestFalse(TEXT("not read"), Viewer->Loaded().Assets->Read().Contains(ProfilePath()));
	}

	// A malformed file, and none at all: the light is as without a profile.
	for (const FString& Text : { FString(TEXT("IESNA:LM-63-2002\nTILT=NONE\nnonsense\n")), FString() })
	{
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		if (!TestTrue(TEXT("package"), WriteProfiled(Text)) || !Open(*this, *Viewer))
		{
			return false;
		}
		const USpotLightComponent* Light = Cast<USpotLightComponent>(Viewer->Loaded().Lights.FindRef(TEXT("can")));
		TestTrue(TEXT("a spot as before"), Light && !Light->IESTexture && Light->Intensity == 700.0f);
		TestTrue(TEXT("listed"), Viewer->Loaded().Proposed.Contains(TEXT("EQ-001 IES profile: not applied")));
	}

	// A profile that differs from its line refuses the package (T-642).
	FPlayWorld Test;
	TestTrue(TEXT("package"), WriteProfiled(Downlight));
	TestTrue(TEXT("changed"), FFileHelper::SaveArrayToFile(Utf8(TEXT("x")), *(PackageDir() / ProfilePath())));
	TestFalse(TEXT("refused"), Test.Viewer()->Open(PackageDir(), Error));
	TestEqual(TEXT("by name"), Error, ProfilePath() + TEXT(" differs from manifest.sha256"));
	return true;
}

#endif
