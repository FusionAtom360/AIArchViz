// SPDX-License-Identifier: MIT
// What the interaction tests share (T-405): a playing world, a small package
// on disk and the selections.json it writes.

#pragma once

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizPawn.h"
#include "ArchVizRuntime.h"
#include "ArchVizViewer.h"
#include "Components/PrimitiveComponent.h"
#include "Engine/Engine.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/WorldSettings.h"
#include "HAL/FileManager.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/SecureHash.h"
#include "Misc/Paths.h"

namespace ArchViz::Tests
{
	// Defined in ArchVizBridgeTests.cpp.
	TArray<uint8> TetrahedronGlb();
}

namespace ArchViz::Tests::Interaction
{
	inline constexpr EAutomationTestFlags InteractionFlags =
		EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter;

	/** A playing world that is destroyed with the test. */
	struct FPlayWorld
	{
		UWorld* World = nullptr;

		FPlayWorld()
		{
			World = UWorld::CreateWorld(EWorldType::Game, false);
			FWorldContext& Context = GEngine->CreateNewWorldContext(EWorldType::Game);
			Context.SetCurrentWorld(World);
			World->InitializeActorsForPlay(FURL());
			World->BeginPlay();
			// Without a game mode, nothing begins play, and nothing would tick.
			World->GetWorldSettings()->NotifyBeginPlay();
		}

		~FPlayWorld()
		{
			GEngine->DestroyWorldContext(World);
			World->DestroyWorld(false);
		}

		AArchVizViewer* Viewer() const
		{
			return World->SpawnActor<AArchVizViewer>();
		}

		AArchVizPawn* Pawn(AArchVizViewer* Viewer) const
		{
			FActorSpawnParameters Params;
			Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
			AArchVizPawn* Out = World->SpawnActor<AArchVizPawn>(FVector::ZeroVector, FRotator::ZeroRotator, Params);
			Out->SetViewer(Viewer);
			return Out;
		}

		template <typename T>
		int32 Count() const
		{
			int32 Out = 0;
			for (TActorIterator<T> It(World); It; ++It)
			{
				++Out;
			}
			return Out;
		}

		template <typename T>
		T* First() const
		{
			TActorIterator<T> It(World);
			return It ? *It : nullptr;
		}

		int32 Tagged(const TCHAR* Id) const
		{
			int32 Count = 0;
			for (TActorIterator<AActor> It(World); It; ++It)
			{
				Count += It->ActorHasTag(Id) ? 1 : 0;
			}
			return Count;
		}
	};

	/** An element drawn as the tetrahedron, `X` meters east of the origin. */
	inline FString Element(const TCHAR* Id, int32 X, const TCHAR* Extra)
	{
		return FString::Printf(
			TEXT("{\"id\":\"%s\",\"mesh\":\"assets/e1.glb\",\"translation\":[%lld,0,0],%s}"),
			Id, static_cast<long long>(X) * 1000000000, Extra);
	}

	inline FString Slot(const TCHAR* Id, const TCHAR* Owner, const TCHAR* Kind, const TCHAR* Options,
		const TCHAR* Selected)
	{
		return FString::Printf(
			TEXT("{\"id\":\"%s\",\"owner\":\"%s\",\"kind\":\"%s\",\"options\":[%s],\"selected\":\"%s\"}"),
			Id, Owner, Kind, Options, Selected);
	}

	/**
	 * A wall with a material and a lighting slot, a door with a model slot, two
	 * occurrences of a type with a material slot, and a slot on a space, which
	 * nothing reaches. Two bookmarks, listed out of name order.
	 */
	inline FString Scene(int32 WallX, const TCHAR* WallSelected, bool bWithDoor, const TCHAR* WalkStart)
	{
		TArray<FString> Elements = {
			Element(TEXT("wall"), WallX,
				TEXT("\"kind\":\"wall\",\"label\":\"W-001\",\"material_slots\":{\"left\":\"m0\"}")),
			Element(TEXT("eq1"), 20,
				TEXT("\"kind\":\"occurrence\",\"label\":\"EQ-001\",\"occurrence\":{\"element_type\":\"type\"}")),
			Element(TEXT("eq2"), 30,
				TEXT("\"kind\":\"occurrence\",\"label\":\"EQ-002\",\"occurrence\":{\"element_type\":\"type\"}")),
		};
		if (bWithDoor)
		{
			Elements.Add(Element(TEXT("door"), 10, TEXT("\"kind\":\"door\"")));
		}
		const TArray<FString> Slots = {
			Slot(TEXT("s1"), TEXT("wall"), TEXT("material"), TEXT("\"m1\",\"m2\""), WallSelected),
			Slot(TEXT("s2"), TEXT("wall"), TEXT("lighting"), TEXT("\"l1\",\"l2\",\"l3\""), TEXT("l1")),
			Slot(TEXT("s3"), TEXT("type"), TEXT("material"), TEXT("\"m3\",\"m4\""), TEXT("m3")),
			Slot(TEXT("s4"), TEXT("door"), TEXT("model"), TEXT("\"v1\",\"v2\""), TEXT("v2")),
			Slot(TEXT("s5"), TEXT("space"), TEXT("material"), TEXT("\"m5\",\"m6\""), TEXT("m5")),
		};
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
			TEXT("\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"Test\"},")
			TEXT("\"storeys\":[{\"id\":\"ground\",\"elevation\":1000000000}],")
			TEXT("\"fiducials\":[],\"elements\":[%s],\"variant_slots\":[%s],")
			TEXT("\"camera_bookmarks\":[")
			TEXT("{\"id\":\"b1\",\"name\":\"Zed\",\"storey\":\"ground\",\"x\":5000000000,\"y\":6000000000,")
			TEXT("\"z\":2600000000,\"heading_millidegrees\":0},")
			TEXT("{\"id\":\"b2\",\"name\":\"Entry\",\"storey\":\"ground\",\"x\":1000000000,\"y\":2000000000,")
			TEXT("\"z\":2700000000,\"heading_millidegrees\":90000}],")
			TEXT("\"default_walk_start\":%s}"),
			*FString::Join(Elements, TEXT(",")), *FString::Join(Slots, TEXT(",")), WalkStart);
	}

	inline FString PackageDir()
	{
		return FPaths::ProjectSavedDir() / TEXT("ArchVizInteractionTest");
	}

	/** A manifest that differs when the scene does, which R asks for (T-666). */
	inline bool WriteManifest(const FString& Json)
	{
		return FFileHelper::SaveStringToFile(FMD5::HashAnsiString(*Json) + TEXT("  scene.json\n"),
			*(PackageDir() / TEXT("manifest.sha256")), FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	}

	inline bool WriteScene(const FString& Json)
	{
		return FFileHelper::SaveStringToFile(Json, *(PackageDir() / TEXT("scene.json")),
				   FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) &&
			WriteManifest(Json);
	}

	inline bool WritePackage(const FString& Json)
	{
		IFileManager::Get().DeleteDirectory(*PackageDir(), false, true);
		return WriteScene(Json) &&
			FFileHelper::SaveArrayToFile(ArchViz::Tests::TetrahedronGlb(), *(PackageDir() / TEXT("assets/e1.glb")));
	}

	inline FString Selections()
	{
		FString Out;
		FFileHelper::LoadFileToString(Out, *(PackageDir() / TEXT("selections.json")));
		return Out;
	}

	/** One entry of selections.json: the choice, and the document's at the time. */
	inline FString Entry(const TCHAR* Slot, const TCHAR* Selected, const TCHAR* Document)
	{
		return FString::Printf(
			TEXT("{\"slot\":\"%s\",\"selected\":\"%s\",\"document\":\"%s\"}"), Slot, Selected, Document);
	}

	/**
	 * selections.json with the selected option of s1 to s5 of Scene(), whose
	 * wall has `WallDocument`.
	 */
	inline FString Expected(const TCHAR* S1, const TCHAR* S2, const TCHAR* S3, const TCHAR* S4, const TCHAR* S5,
		const TCHAR* WallDocument)
	{
		return FString::Printf(TEXT("{\"schema_version\":1,\"project\":\"p\",\"selections\":[%s,%s,%s,%s,%s]}"),
			*Entry(TEXT("s1"), S1, WallDocument), *Entry(TEXT("s2"), S2, TEXT("l1")), *Entry(TEXT("s3"), S3, TEXT("m3")),
			*Entry(TEXT("s4"), S4, TEXT("v2")), *Entry(TEXT("s5"), S5, TEXT("m5")));
	}

	inline bool Open(FAutomationTestBase& Test, AArchVizViewer& Viewer)
	{
		FString Error;
		const bool Opened = Viewer.Open(PackageDir(), Error);
		return Test.TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Opened);
	}

	/** Whether an element's mesh is drawn in the material id's color. */
	inline bool Colored(const AArchVizViewer& Viewer, const TCHAR* Id, const TCHAR* Material)
	{
		UPrimitiveComponent* Mesh = Cast<UPrimitiveComponent>(Viewer.Loaded().Elements.FindRef(Id));
		UMaterialInstanceDynamic* Instance =
			Mesh ? Cast<UMaterialInstanceDynamic>(Mesh->GetMaterial(0)) : nullptr;
		FLinearColor Color;
		return Instance && Instance->GetVectorParameterValue(FName(TEXT("Color")), Color) &&
			Color.Equals(ArchViz::StandInColor(Material), 1e-3f);
	}

	/** The frames of a reload under way, to its end or to a wait (T-670). */
	inline void Finish(AArchVizPawn& Pawn)
	{
		while (Pawn.Reloading())
		{
			Pawn.UpdateReload(0);
		}
	}

	/** R, and the frames it takes. */
	inline void Reload(AArchVizPawn& Pawn)
	{
		Pawn.ReloadScene();
		Finish(Pawn);
	}

	/** Faces the pawn at the element `X` meters east: its face at UE y = 0. */
	inline void Face(AArchVizPawn& Pawn, int32 X)
	{
		Pawn.Stand(FVector(X * 100.0 + 20, 300, 100), 0, -90);
	}
}

#endif
